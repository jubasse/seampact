//! The TypeScript source parts every front target's query modules share (ADR 0021 "The generated
//! API", "Keys"): the types each operation reads from the client, the `isContractError` guard,
//! the resource union, the next-page constants and the `keys` object.

use seampact_family_fetch_client::texts;
use seampact_family_typescript::{literal_union, property_key, string_literal};
use seampact_json::{JsonNumber, JsonValue, stringify_json};
use seampact_plan::queries::{NextPageRule, QueryForm, QueryOperation, QueryPlan, RequestMember};
use seampact_plan::target_options::{FrontErrors, StaleTimeMode};

/// How a queries module narrows an error to the client's `ContractError`.
///
/// `instanceof ContractError` would widen a query error's `Error` member to
/// `ContractError<any, any>`.
pub const CONTRACT_ERROR_GUARD: &str = "/** Narrows a query or mutation error to the client's `ContractError` of its operation, keeping its failure type. */\nexport function isContractError<Thrown>(error: Thrown): error is Extract<Thrown, ContractError<string, unknown>> {\nreturn error instanceof ContractError;\n}";

/// The client call's result as the query data: the success or a thrown error, or the whole result.
pub const METHOD_RESULT_TYPE: &str = "type MethodResult<Method> = Method extends (...args: never) => Promise<infer Result> ? Result : never;";

/// The type of options whose `call` is required, for a client method that requires a timeout.
pub const REQUIRED_CALL_TYPE: &str = "/** Options whose `call` is required: the client method requires a timeout. */\nexport type WithRequiredCall<Options extends { readonly call?: unknown }> = Options & { readonly call: NonNullable<Options[\"call\"]> };";

const KEY_ROOT_NAME: &str = "ROOT";

/// The specifiers a queries module imports the client and the runtime from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueriesImports {
    /// The client module.
    pub client: String,
    /// The front runtime.
    pub runtime: String,
}

/// Which forms the plan's operations take, so a module imports only what it uses.
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per form, as the TypeScript's PlanForms"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanForms {
    /// Some operation is a query.
    pub query: bool,
    /// Some operation has an infinite query.
    pub infinite: bool,
    /// Some operation is a mutation.
    pub mutation: bool,
    /// Some operation has an idempotency header.
    pub idempotency: bool,
    /// Some operation needs a timeout from the caller.
    pub timeout: bool,
}

/// Where a library keeps an operation's error: in each operation's `error` member, or in one
/// store-wide type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorMember {
    /// In each operation's `error` member.
    PerOperation,
    /// In one store-wide type.
    StoreWide,
}

/// The forms the operations of `plan` take.
#[must_use]
pub fn plan_forms(plan: &QueryPlan) -> PlanForms {
    let operations = &plan.operations;

    PlanForms {
        query: operations
            .iter()
            .any(|operation| operation.form == QueryForm::Query),
        infinite: operations
            .iter()
            .any(|operation| operation.names.infinite.is_some()),
        mutation: operations
            .iter()
            .any(|operation| operation.form == QueryForm::Mutation),
        idempotency: operations
            .iter()
            .any(|operation| operation.idempotency_header_key.is_some()),
        timeout: operations.iter().any(|operation| operation.needs_timeout),
    }
}

/// `OperationTypes`, `AnyOperationTypes` and `<Api>Operations`: per operation its request, call
/// options, data (headers as a plain record) and, unless the library keeps one store-wide error
/// type, its error, read from the client method.
#[must_use]
pub fn operation_types_source(
    api: &str,
    operations: &[QueryOperation],
    errors: FrontErrors,
    error_member: ErrorMember,
) -> String {
    let throws_errors = errors == FrontErrors::Throw;
    let per_operation = error_member == ErrorMember::PerOperation;
    let data = if throws_errors {
        "WithPlainHeaders<SuccessOf<MethodResult<Method>>>"
    } else {
        "WithPlainHeaders<MethodResult<Method>>"
    };
    let error = if throws_errors {
        "ContractError<Id, FailureOf<MethodResult<Method>>> | Error"
    } else {
        "Error"
    };
    let error_comment = if throws_errors {
        "a declared error or an unexpected answer as the client's `ContractError`, or the client's rejection"
    } else {
        "the client's rejection (network failure, timeout or abort); declared errors are data"
    };
    let comment = if per_operation {
        format!(
            "What a query reads from one client method: its request, call options, data (headers as a plain record) and error ({error_comment})."
        )
    } else {
        "What an endpoint reads from one client method: its request, call options and data (headers as a plain record).".to_owned()
    };
    // The operation id types a thrown `ContractError` only; data errors leave it out, as an
    // unused type parameter.
    let types_id = throws_errors && per_operation;
    let id_parameter = if types_id { "Id extends string, " } else { "" };
    let error_lines = if per_operation {
        format!("error: {error};\n")
    } else {
        String::new()
    };
    let any_error_line = if per_operation {
        "error: unknown;\n"
    } else {
        ""
    };
    let members: Vec<String> = operations
        .iter()
        .map(|operation| {
            let id_argument = if types_id {
                format!("{}, ", string_literal(operation.operation_id.as_str()))
            } else {
                String::new()
            };

            format!(
                "{}: OperationTypes<{id_argument}Client[{}]>;",
                property_key(&operation.names.base),
                string_literal(&operation.names.base)
            )
        })
        .collect();

    [
        METHOD_RESULT_TYPE.to_owned(),
        format!(
            "/** {comment} */\nexport interface OperationTypes<{id_parameter}Method extends (...args: never) => Promise<ClientResult>> {{\nrequest: Parameters<Method>[0];\ncall: NonNullable<Parameters<Method>[1]>;\ndata: {data};\n{error_lines}}}"
        ),
        format!(
            "/** Any operation's types. */\nexport interface AnyOperationTypes {{\nrequest: unknown;\ncall: unknown;\ndata: unknown;\n{any_error_line}}}"
        ),
        format!(
            "/** The types of each operation, read from the client. */\nexport interface {api}Operations {{\n{}\n}}",
            members.join("\n")
        ),
    ]
    .join("\n\n")
}

/// The expression that turns the client call `call` into the query data: the plain result under
/// `errors: data`, else the success or a thrown `ContractError`.
#[must_use]
pub fn result_expression(operation: &QueryOperation, call: &str, errors: FrontErrors) -> String {
    if errors == FrontErrors::Data {
        return format!("withPlainHeaders({call})");
    }

    format!(
        "successOrThrow({call}, (failure) => new ContractError({}, failure))",
        string_literal(operation.operation_id.as_str())
    )
}

/// The `options` parameter of a factory member: required when the client method requires a
/// timeout, else defaulted to `{}`.
#[must_use]
pub fn factory_options_parameter(operation: &QueryOperation, type_text: &str) -> String {
    if operation.needs_timeout {
        format!("options: WithRequiredCall<{type_text}>")
    } else {
        format!("options: {type_text} = {{}}")
    }
}

/// The `staleTime` member of a query's options under `staleTime: contract`: the contract's
/// freshness.
#[must_use]
pub fn stale_time_member(operation: &QueryOperation, stale_time: StaleTimeMode) -> String {
    if stale_time == StaleTimeMode::Contract {
        format!("staleTime: {},\n", operation.freshness_ms)
    } else {
        String::new()
    }
}

/// `<Api>Operations["<op>"]`.
#[must_use]
pub fn operation_type(operation: &QueryOperation, api: &str) -> String {
    format!("{api}Operations[{}]", string_literal(&operation.names.base))
}

/// The union of the resource types, `never` when the api has none.
#[must_use]
pub fn resource_union(resources: &[String]) -> String {
    literal_union(resources)
}

/// `<Api>Resource`: the resource types the keys of the api sit under.
#[must_use]
pub fn resource_type_source(plan: &QueryPlan) -> String {
    format!(
        "/** The resource types the keys of the api sit under. */\nexport type {}Resource = {};",
        plan.api_name,
        resource_union(&plan.resources)
    )
}

/// `<Api>QueriesSettings`: the factory's settings.
#[must_use]
pub fn settings_type_source(api: &str) -> String {
    format!(
        "/** The factory settings: `idempotencyKey` replaces `crypto.randomUUID` as the idempotency key generator. */\nexport interface {api}QueriesSettings {{\nreadonly idempotencyKey?: () => string;\n}}"
    )
}

/// The name as an upper-case constant: a word break before each capital that follows a
/// lower-case letter or a digit.
#[must_use]
pub fn constant_case(name: &str) -> String {
    let mut constant = String::new();
    let mut previous: Option<char> = None;

    for character in name.chars() {
        let follows_word_end =
            previous.is_some_and(|before| before.is_ascii_lowercase() || before.is_ascii_digit());

        if character.is_ascii_uppercase() && follows_word_end {
            constant.push('_');
        }

        constant.extend(character.to_uppercase());
        previous = Some(character);
    }

    constant
}

/// The operation's base name as an upper-case constant.
#[must_use]
pub fn constant_case_of(operation: &QueryOperation) -> String {
    constant_case(&operation.names.base)
}

/// The constant that holds an operation's next-page rule.
#[must_use]
pub fn next_page_constant_name(operation: &QueryOperation) -> String {
    format!("{}_PAGES", constant_case_of(operation))
}

/// One constant per infinite query: its next-page rule.
#[must_use]
pub fn next_page_constants(operations: &[QueryOperation]) -> Vec<String> {
    operations
        .iter()
        .filter_map(|operation| {
            let rule = operation.next_page.as_ref()?;

            operation.names.infinite.as_ref()?;

            Some(format!(
                "/** How the infinite query of `{}` builds its next page's request. */\nconst {}: NextPageRule = {};",
                operation.names.base,
                next_page_constant_name(operation),
                stringify_json(&next_page_rule_json(rule))
            ))
        })
        .collect()
}

/// The rule as the front runtime's `NextPageRule` object, its members in the order the plan
/// writes them.
fn next_page_rule_json(rule: &NextPageRule) -> JsonValue {
    match rule {
        NextPageRule::Cursor { member } => JsonValue::object([
            ("position", JsonValue::text("cursor")),
            ("member", request_member_json(member)),
        ]),
        NextPageRule::Paged {
            position,
            member,
            limit,
            default_limit,
            base,
            evidence,
        } => {
            let mut members = vec![
                ("position", JsonValue::text(position.as_str())),
                ("member", request_member_json(member)),
            ];

            if let Some(limit_member) = limit {
                members.push(("limit", request_member_json(limit_member)));
            }

            if let Some(limit_default) = default_limit {
                members.push((
                    "defaultLimit",
                    JsonValue::Number(JsonNumber::from_i64(*limit_default)),
                ));
            }

            members.push(("base", JsonValue::Number(JsonNumber::from_i64(*base))));
            members.push((
                "evidence",
                JsonValue::Array(
                    evidence
                        .iter()
                        .map(|fact| JsonValue::text(fact.as_str()))
                        .collect(),
                ),
            ));

            JsonValue::object(members)
        }
    }
}

fn request_member_json(member: &RequestMember) -> JsonValue {
    JsonValue::object([
        ("in", JsonValue::text(member.placement.as_str())),
        ("key", JsonValue::text(&member.key)),
    ])
}

/// The `keys` object: `all`, `resource` and, per query, its key (and its infinite key).
#[must_use]
pub fn keys_object_source(plan: &QueryPlan, absent_request: Option<&str>) -> String {
    let api = &plan.api_name;
    let members: Vec<String> = plan
        .operations
        .iter()
        .flat_map(|operation| key_member_sources(operation, api, absent_request))
        .collect();

    format!(
        "const keys = {{\nall: [{KEY_ROOT_NAME}] as const,\nresource: (type: {api}Resource) => [{KEY_ROOT_NAME}, {{ resource: type }}] as const,\n{}\n}};",
        members.join("\n")
    )
}

fn key_prefix(operation: &QueryOperation) -> String {
    match &operation.resource {
        None => KEY_ROOT_NAME.to_owned(),
        Some(resource) => format!(
            "{KEY_ROOT_NAME}, {{ resource: {} }}",
            string_literal(resource)
        ),
    }
}

fn key_member_sources(
    operation: &QueryOperation,
    api: &str,
    absent_request: Option<&str>,
) -> Vec<String> {
    if operation.form != QueryForm::Query {
        return Vec::new();
    }

    let names = &operation.names;
    let request = format!("request: {}[\"request\"]", operation_type(operation, api));
    let filled = stringify_json(&texts(&operation.filled_header_keys));
    let fallback = absent_request.map_or_else(String::new, |absent| format!(" ?? {absent}"));
    let keyed = format!("keyRequest(request, {filled}){fallback}");
    let id = string_literal(operation.operation_id.as_str());
    let prefix = key_prefix(operation);
    let plain = format!(
        "{}: ({request}) => [{prefix}, {id}, {keyed}] as const,",
        property_key(&names.base)
    );

    let Some(infinite) = &names.infinite else {
        return vec![plain];
    };

    vec![
        plain,
        format!(
            "{}: ({request}) => [{prefix}, {id}, \"infinite\", {keyed}] as const,",
            property_key(&infinite.key)
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_word_break_before_a_capital_after_a_lower_case_letter_or_a_digit() {
        assert_eq!(constant_case("listTasks"), "LIST_TASKS");
        assert_eq!(constant_case("getV2Item"), "GET_V2_ITEM");
        assert_eq!(constant_case("a1B"), "A1_B");
        assert_eq!(constant_case("ABC"), "ABC");
        assert_eq!(constant_case("health"), "HEALTH");
        assert_eq!(constant_case(""), "");
    }

    #[test]
    fn a_resource_union_is_never_when_the_api_has_no_resource() {
        assert_eq!(resource_union(&[]), "never");
        assert_eq!(
            resource_union(&["drafts".to_owned(), "tasks".to_owned()]),
            "\"drafts\" | \"tasks\""
        );
    }
}
