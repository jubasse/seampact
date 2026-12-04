//! The client module: a plan per operation, the `Client` interface typed from the types link, and
//! `createClient`.

use seampact_family_typescript::{ImportClause, import_statement, property_key, string_literal};
use seampact_js::cmp_utf16;
use seampact_json::stringify_json;
use seampact_plan::client::{PlannedOperation, SuccessPlan};
use seampact_target::{
    ClientErrorStyle, ExportRef, ImportSpecifierStyle, Link, OperationTypeExports, import_specifier,
};

use crate::plan_json::operation_plan_json;
use crate::type_namespace::type_namespace_name;

/// The module that holds the client.
pub const CLIENT_MODULE: &str = "client";
/// The module that holds the runtime.
pub const RUNTIME_MODULE: &str = "runtime";
/// The api's index module.
pub const INDEX_MODULE: &str = "index";
/// The extension of every generated module.
pub const MODULE_EXTENSION: &str = ".ts";

const MODULE_SUFFIX: &str = ".js";

const RUNTIME_VALUES: [&str; 4] = [
    "callOperation",
    "callOperationOrThrow",
    "checkClientConfig",
    "ContractError",
];
const RUNTIME_TYPES: [&str; 13] = [
    "CallArguments",
    "CallOptions",
    "CallResult",
    "ClientConfig",
    "ClientInput",
    "ErrorResult",
    "NotModifiedResult",
    "OperationPlan",
    "PagedOutput",
    "ReplayFlag",
    "SuccessResult",
    "TimedCallArguments",
    "UnexpectedResult",
];

/// One operation as the client module writes it: its method name, plan and the types link
/// exports it reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientOperation {
    /// The operation id.
    pub id: String,
    /// The member of `Client` that calls it.
    pub method_name: String,
    /// The HTTP method as the IR writes it.
    pub method: String,
    /// The path template.
    pub path: String,
    /// The operation's plan.
    pub planned: PlannedOperation,
    /// The exports of its types.
    pub types: OperationTypeExports,
}

/// The source of the client module: a plan per operation, the `Client` interface typed from the
/// types link, and `createClient`.
#[must_use]
pub fn client_module_source(
    operations: &[ClientOperation],
    types_link: &Link,
    error_style: ClientErrorStyle,
) -> String {
    let client_file = format!("{CLIENT_MODULE}{MODULE_EXTENSION}");
    let namespaces = type_namespaces(operations);
    let type_of = |export_ref: &ExportRef| {
        format!(
            "{}.{}",
            type_namespace_name(&export_ref.module),
            export_ref.export
        )
    };
    let import_lines: Vec<String> = namespaces
        .iter()
        .map(|module| {
            let types_module = ExportRef {
                module: module.clone(),
                export: String::new(),
            };
            let specifier = import_specifier(
                types_link,
                &types_module,
                &client_file,
                ImportSpecifierStyle::default(),
            );

            import_statement(
                ImportClause::TypeNamespace(&type_namespace_name(module)),
                &specifier,
            )
        })
        .collect();

    let mut body_parts = vec![
        plans_source(operations),
        client_interface_source(operations, &type_of, error_style),
    ];

    if error_style == ClientErrorStyle::Throw {
        body_parts.push(contract_error_source(operations, &type_of));
    }

    body_parts.push(create_client_source(operations, error_style));

    let body = body_parts.join("\n\n");
    let mut header_lines = import_lines;

    header_lines.push(runtime_import(&body));

    [header_lines.join("\n"), body].join("\n\n")
}

/// The modules the client imports its types from, in UTF-16 order, each once.
fn type_namespaces(operations: &[ClientOperation]) -> Vec<String> {
    let mut modules: Vec<String> = operations
        .iter()
        .flat_map(|operation| {
            [
                operation.types.input.module.clone(),
                operation.types.output.module.clone(),
                operation.types.errors.module.clone(),
            ]
        })
        .collect();

    modules.sort_by(|left, right| cmp_utf16(left, right));
    modules.dedup();

    modules
}

/// Whether `name` appears in `body` as a whole word, as a `\b<name>\b` test reads it.
fn is_used(name: &str, body: &str) -> bool {
    body.match_indices(name).any(|(start, matched)| {
        let before = body.get(..start).and_then(|head| head.chars().next_back());
        let after = body
            .get(start + matched.len()..)
            .and_then(|tail| tail.chars().next());

        !before.is_some_and(is_word_character) && !after.is_some_and(is_word_character)
    })
}

fn is_word_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

fn runtime_import(body: &str) -> String {
    let values = RUNTIME_VALUES.iter().filter(|name| is_used(name, body));
    let types = RUNTIME_TYPES
        .iter()
        .filter(|name| is_used(name, body))
        .map(|name| format!("type {name}"));
    let names: Vec<String> = values.map(|name| (*name).to_owned()).chain(types).collect();

    format!(
        "import {{ {} }} from \"./{RUNTIME_MODULE}{MODULE_SUFFIX}\";",
        names.join(", ")
    )
}

fn plans_source(operations: &[ClientOperation]) -> String {
    let members: Vec<String> = operations
        .iter()
        .map(|operation| {
            format!(
                "{}: {},",
                property_key(&operation.method_name),
                stringify_json(&operation_plan_json(&operation.planned.plan))
            )
        })
        .collect();

    format!(
        "const plans = {{\n{}\n}} satisfies Record<string, OperationPlan>;",
        members.join("\n")
    )
}

fn client_interface_source(
    operations: &[ClientOperation],
    type_of: &dyn Fn(&ExportRef) -> String,
    error_style: ClientErrorStyle,
) -> String {
    let members: Vec<String> = operations
        .iter()
        .map(|operation| {
            let success = success_type(operation, type_of);
            let result = if error_style == ClientErrorStyle::Throw {
                success
            } else {
                format!(
                    "CallResult<{success}, {}>",
                    type_of(&operation.types.errors)
                )
            };
            let route = escape_jsdoc(&format!(
                "{} {}",
                operation.method.to_uppercase(),
                operation.path
            ));

            format!(
                "/** `{route}` */\n{}(...args: {}): Promise<{result}>;",
                property_key(&operation.method_name),
                arguments_type(&operation.planned, &type_of(&operation.types.input))
            )
        })
        .collect();
    let thrown = if error_style == ClientErrorStyle::Throw {
        " A declared error or an unexpected answer is thrown as a `ClientContractError`."
    } else {
        ""
    };

    format!(
        "/** One method per operation.{thrown} A network failure, a timeout or an abort rejects. */\nexport interface Client {{\n{}\n}}",
        members.join("\n\n")
    )
}

fn escape_jsdoc(text: &str) -> String {
    text.replace("*/", "*\\/")
}

fn success_type(operation: &ClientOperation, type_of: &dyn Fn(&ExportRef) -> String) -> String {
    let plan = &operation.planned.plan;
    let extra = if plan.idempotency.is_none() {
        "{}"
    } else {
        "ReplayFlag"
    };
    let success = format!(
        "SuccessResult<{}, {extra}>",
        output_type(operation, type_of)
    );

    if plan.not_modified {
        format!("{success} | NotModifiedResult")
    } else {
        success
    }
}

fn output_type(operation: &ClientOperation, type_of: &dyn Fn(&ExportRef) -> String) -> String {
    let output = type_of(&operation.types.output);
    let pages: Vec<(&i64, &Vec<seampact_plan::client::PageFact>)> = operation
        .planned
        .plan
        .successes
        .iter()
        .filter_map(|success| match success {
            SuccessPlan::Page { status, facts, .. } => Some((status, facts)),
            _ => None,
        })
        .collect();

    let Some((_, first_facts)) = pages.first() else {
        return output;
    };

    let statuses: Vec<String> = pages.iter().map(|(status, _)| status.to_string()).collect();
    let facts: Vec<String> = first_facts
        .iter()
        .map(|fact| {
            format!(
                "{}{}: {};",
                property_key(&fact.role),
                if fact.required { "" } else { "?" },
                fact_type(fact.value)
            )
        })
        .collect();

    format!(
        "PagedOutput<{output}, {}, {{\n{}\n}}>",
        statuses.join(" | "),
        facts.join("\n")
    )
}

fn fact_type(value: seampact_plan::client::FactValue) -> &'static str {
    match value {
        seampact_plan::client::FactValue::Number => "number",
        seampact_plan::client::FactValue::Text => "string",
        seampact_plan::client::FactValue::Boolean => "boolean",
    }
}

fn arguments_type(planned: &PlannedOperation, input_type: &str) -> String {
    let filled: Vec<String> = planned
        .filled_header_keys
        .iter()
        .map(|key| string_literal(key))
        .collect();
    let filled_union = if filled.is_empty() {
        "never".to_owned()
    } else {
        filled.join(" | ")
    };
    let input = format!("ClientInput<{input_type}, {filled_union}>");

    if planned.needs_timeout {
        format!("TimedCallArguments<{input}>")
    } else {
        format!("CallArguments<{input}, CallOptions>")
    }
}

fn contract_error_source(
    operations: &[ClientOperation],
    type_of: &dyn Fn(&ExportRef) -> String,
) -> String {
    let variants: Vec<String> = operations
        .iter()
        .map(|operation| {
            format!(
                "ContractError<{}, ErrorResult<{}> | UnexpectedResult>",
                string_literal(&operation.id),
                type_of(&operation.types.errors)
            )
        })
        .collect();
    let union = if variants.is_empty() {
        "never".to_owned()
    } else {
        variants.join(" | ")
    };

    [
        format!(
            "/** What a method throws: narrow on `operation` to read the declared errors of that operation. */\nexport type ClientContractError = {union};"
        ),
        "export function isClientContractError(error: unknown): error is ClientContractError {\nreturn error instanceof ContractError;\n}".to_owned(),
    ]
    .join("\n\n")
}

fn create_client_source(operations: &[ClientOperation], error_style: ClientErrorStyle) -> String {
    let members: Vec<String> = operations
        .iter()
        .map(|operation| {
            let plan = format!("plans[{}]", string_literal(&operation.method_name));
            let call = if error_style == ClientErrorStyle::Throw {
                format!(
                    "callOperationOrThrow({}, config, {plan}, ...args)",
                    string_literal(&operation.id)
                )
            } else {
                format!("callOperation(config, {plan}, ...args)")
            };

            format!(
                "{}: (...args) => {call},",
                property_key(&operation.method_name)
            )
        })
        .collect();

    format!(
        "/** The client of every operation, sending to `config.baseUrl` with the platform fetch unless `config.fetch` is given. */\nexport function createClient(config: ClientConfig): Client {{\ncheckClientConfig(config, plans);\n\nreturn {{\n{}\n}};\n}}",
        members.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use seampact_ir::HttpMethod;
    use seampact_plan::client::OperationPlan;

    use super::*;

    fn operation_with_modules(input: &str, output: &str, errors: &str) -> ClientOperation {
        let export = |module: &str| ExportRef {
            module: module.to_owned(),
            export: "Name".to_owned(),
        };

        ClientOperation {
            id: "getTask".to_owned(),
            method_name: "getTask".to_owned(),
            method: "get".to_owned(),
            path: "/tasks".to_owned(),
            planned: PlannedOperation {
                plan: OperationPlan {
                    method: HttpMethod::Get,
                    path: "/tasks".to_owned(),
                    query: Vec::new(),
                    headers: Vec::new(),
                    has_json_body: false,
                    idempotency: None,
                    budget_ms: None,
                    deadline_header: None,
                    successes: Vec::new(),
                    not_modified: false,
                    errors: Vec::new(),
                },
                filled_header_keys: Vec::new(),
                needs_timeout: false,
            },
            types: OperationTypeExports {
                input: export(input),
                output: export(output),
                errors: export(errors),
            },
        }
    }

    #[test]
    fn sorts_the_type_modules_by_utf16_unit_and_lists_each_once() {
        let operations = [operation_with_modules("\u{FF5E}", "\u{1F600}", "\u{FF5E}")];

        // U+1F600 is the pair D83D DE00 in UTF-16, which sorts before U+FF5E.
        assert_eq!(
            type_namespaces(&operations),
            ["\u{1F600}".to_owned(), "\u{FF5E}".to_owned()]
        );
    }

    #[test]
    fn a_runtime_name_counts_as_used_only_as_a_whole_word() {
        assert!(is_used("callOperation", "return callOperation(config)"));
        assert!(is_used("ContractError", "x instanceof $ContractError"));
        assert!(is_used("ContractError", "é.ContractError"));
        assert!(!is_used("callOperation", "callOperationOrThrow(config)"));
        assert!(!is_used("ContractError", "MyContractError, _ContractError"));
        assert!(!is_used("CallOptions", "TimedCallOptions"));
    }

    #[test]
    fn imports_the_values_before_the_types_in_the_runtime_order() {
        let body = "SuccessResult<A> callOperationOrThrow ContractError CallResult";

        assert_eq!(
            runtime_import(body),
            "import { callOperationOrThrow, ContractError, type CallResult, type SuccessResult } from \"./runtime.js\";"
        );
    }
}
