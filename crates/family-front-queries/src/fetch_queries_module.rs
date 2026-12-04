//! The `queries.ts` of one api for plain fetch, shared by the front targets (ADR 0021 "Plain
//! fetch"): the types each operation reads from the client and `create<Api>Queries`, which
//! returns per operation the fetcher its hook or composable calls. It has no keys and imports no
//! framework, so server code reads its data with it.

use seampact_family_typescript::{ImportClause, import_statement, property_key, string_literal};
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::target_options::FrontErrors;

use crate::operation_sources::{
    CONTRACT_ERROR_GUARD, ErrorMember, QueriesImports, operation_type, operation_types_source,
    plan_forms, result_expression, settings_type_source,
};

/// The options the plain fetch queries module reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchQueriesOptions {
    /// Declared errors thrown, or returned as data.
    pub errors: FrontErrors,
}

/// The source of the plain fetch `queries.ts`.
#[must_use]
pub fn fetch_queries_module_source(
    plan: &QueryPlan,
    options: FetchQueriesOptions,
    imports: &QueriesImports,
) -> String {
    let api = &plan.api_name;
    let forms = plan_forms(plan);
    let throws_errors = options.errors == FrontErrors::Throw;
    let mut runtime_names: Vec<&str> = if throws_errors {
        vec!["type FailureOf", "type SuccessOf", "successOrThrow"]
    } else {
        vec!["withPlainHeaders"]
    };

    if forms.idempotency {
        runtime_names.extend([
            "IdempotencyKeys",
            "idempotencyKeyGenerator",
            "withIdempotencyKey",
        ]);
    }

    if forms.query {
        runtime_names.push("runWithSignal");
    }

    runtime_names.extend(["type ClientResult", "type WithPlainHeaders"]);

    let client_names = if throws_errors {
        "type Client, ContractError"
    } else {
        "type Client"
    };
    let mut parts = vec![
        [
            import_statement(ImportClause::Named(client_names), &imports.client),
            import_statement(
                ImportClause::Named(&runtime_names.join(", ")),
                &imports.runtime,
            ),
        ]
        .join("\n"),
        operation_types_source(
            api,
            &plan.operations,
            options.errors,
            ErrorMember::PerOperation,
        ),
    ];

    if throws_errors {
        parts.push(CONTRACT_ERROR_GUARD.to_owned());
    }

    parts.push(settings_type_source(api));
    parts.push(factory_source(plan, options, forms.idempotency));

    parts.join("\n\n")
}

fn factory_source(plan: &QueryPlan, options: FetchQueriesOptions, has_idempotency: bool) -> String {
    let api = &plan.api_name;
    let members: Vec<String> = plan
        .operations
        .iter()
        .map(|operation| member_source(operation, api, options))
        .collect();
    let idempotency = if has_idempotency {
        "const idempotencyKeys = new IdempotencyKeys(idempotencyKeyGenerator(settings.idempotencyKey));\n\n"
    } else {
        ""
    };
    let settings_parameter = if has_idempotency {
        "settings"
    } else {
        "_settings"
    };

    format!(
        r"/**
 * Per operation, the fetcher of its query, called with an abort signal, or of its mutation, called with the request
 * and one attempt object per `mutate`: every call with the same attempt sends the same idempotency key.
 */
export function create{api}Queries(client: Client, {settings_parameter}: {api}QueriesSettings = {{}}) {{
{idempotency}return {{
{},
}};
}}

/** What `create{api}Queries` returns. */
export type {api}Queries = ReturnType<typeof create{api}Queries>;",
        members.join(",\n\n")
    )
}

/// The parameter that carries the call options: required when the client method requires a
/// timeout.
fn call_parameter(operation: &QueryOperation, types: &str) -> String {
    if operation.needs_timeout {
        format!("call: {types}[\"call\"]")
    } else {
        format!("call?: {types}[\"call\"]")
    }
}

fn member_source(operation: &QueryOperation, api: &str, options: FetchQueriesOptions) -> String {
    match operation.form {
        QueryForm::Mutation => mutation_source(operation, api, options),
        QueryForm::Query => query_source(operation, api, options),
    }
}

fn query_source(operation: &QueryOperation, api: &str, options: FetchQueriesOptions) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let call = format!(
        "await runWithSignal(call, signal, (callWithSignal) => client.{}(request, callWithSignal))",
        names.base
    );

    format!(
        r#"{}(request: {types}["request"], {}) {{
return {{
fetcher: async (signal: AbortSignal): Promise<{types}["data"]> => {},
}};
}}"#,
        property_key(&names.options),
        call_parameter(operation, &types),
        result_expression(operation, &call, options.errors)
    )
}

fn mutation_source(operation: &QueryOperation, api: &str, options: FetchQueriesOptions) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let keyed = operation.idempotency_header_key.is_some();
    let request = match &operation.idempotency_header_key {
        Some(header_key) => format!(
            "withIdempotencyKey(request, {}, () => idempotencyKeys.keyFor(attempt))",
            string_literal(header_key)
        ),
        None => "request".to_owned(),
    };
    let attempt_parameter = if keyed { "attempt" } else { "_attempt" };
    let call = format!("await client.{}({request}, {{ ...call }})", names.base);

    format!(
        r#"{}({}) {{
return {{
fetcher: async (request: {types}["request"], {attempt_parameter}: object): Promise<{types}["data"]> => {},
}};
}}"#,
        property_key(&names.options),
        call_parameter(operation, &types),
        result_expression(operation, &call, options.errors)
    )
}
