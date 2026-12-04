//! The `queries.ts` of one api for Pinia Colada: the operation types, the caller option types and
//! `create<Api>Queries`, which returns `keys` and an options factory per operation, built with
//! Pinia Colada's `define*Options` so the options' key read back from the cache keeps its data
//! type. It imports no composable. Pinia Colada keys are JSON values, so the key of an operation
//! with no request ends in `null`; a mutation that refreshes a resource takes the app's query
//! cache, which only a component or a store can inject.

use seampact_family_front_queries::{
    CONTRACT_ERROR_GUARD, ErrorMember, PlanForms, QueriesImports, REQUIRED_CALL_TYPE,
    factory_options_parameter, keys_object_source, next_page_constant_name, next_page_constants,
    operation_type, operation_types_source, plan_forms, resource_type_source, result_expression,
    settings_type_source, stale_time_member,
};
use seampact_family_typescript::{ImportClause, import_statement, property_key, string_literal};
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::target_options::{FrontErrors, InvalidateMode, StaleTimeMode};

/// The module the generated Pinia Colada sources import from.
pub const PINIA_COLADA_MODULE: &str = "@pinia/colada";

// A key segment for an operation with no request: Pinia Colada keys take no `undefined`.
const ABSENT_REQUEST_SEGMENT: &str = "null";

const CALL_OPTION: &str = r#"readonly call?: Operation["call"]"#;
const INFINITE_OPTIONS: &str =
    r#"DefineInfiniteQueryOptions<Operation["data"], Operation["error"], Operation["request"]>"#;

/// The options the Pinia Colada queries module reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PiniaColadaQueriesOptions {
    /// Declared errors thrown, or returned as data.
    pub errors: FrontErrors,
    /// What a mutation invalidates.
    pub invalidate: InvalidateMode,
    /// How long a query stays fresh.
    pub stale_time: StaleTimeMode,
}

/// Whether a mutation refreshes the queries of its resource, so its options take the query cache.
#[must_use]
pub fn refreshes_resource(operation: &QueryOperation, invalidate: InvalidateMode) -> bool {
    operation.form == QueryForm::Mutation
        && invalidate == InvalidateMode::Resource
        && operation.resource.is_some()
}

fn caller_option_types_source(forms: PlanForms) -> String {
    let call = CALL_OPTION;
    let infinite_options = INFINITE_OPTIONS;
    let mut sources: Vec<String> = Vec::new();

    if forms.query {
        sources.push(format!(
            "/** The caller's query options, spread after the generated ones; `call` passes the client's call options. */\nexport type QueryCallerOptions<Operation extends AnyOperationTypes> = Omit<DefineQueryOptions<Operation[\"data\"], Operation[\"error\"]>, \"query\" | \"key\"> & {{\nreadonly key?: EntryKey;\n{call};\n}};"
        ));
    }

    if forms.infinite {
        sources.push(format!(
            "/** The caller's infinite query options; the pages start from the request and follow the contract's page facts unless the caller sets them. */\nexport type InfiniteQueryCallerOptions<Operation extends AnyOperationTypes> = Omit<{infinite_options}, \"query\" | \"key\" | \"initialPageParam\" | \"getNextPageParam\"> & Partial<Pick<{infinite_options}, \"initialPageParam\" | \"getNextPageParam\">> & {{\nreadonly key?: EntryKey;\n{call};\n}};"
        ));
    }

    if forms.mutation {
        sources.push(format!(
            "/** The caller's mutation options; its `onSuccess` runs after the generated refresh. */\nexport type MutationCallerOptions<Operation extends AnyOperationTypes, OnMutateResult extends Record<string, unknown> = Record<never, never>> = Omit<UseMutationOptions<Operation[\"data\"], Operation[\"request\"], Operation[\"error\"], OnMutateResult>, \"mutation\"> & {{\n{call};\n}};"
        ));
    }

    sources.push(REQUIRED_CALL_TYPE.to_owned());

    sources.join("\n\n")
}

fn factory_source(
    plan: &QueryPlan,
    options: PiniaColadaQueriesOptions,
    has_idempotency: bool,
) -> String {
    let api = &plan.api_name;
    let members: Vec<String> = plan
        .operations
        .iter()
        .flat_map(|operation| member_sources(operation, api, options))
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
    let keys = keys_object_source(plan, Some(ABSENT_REQUEST_SEGMENT));

    format!(
        r"/**
 * The api's keys and, per operation, its query, infinite query or mutation options over `client`, for
 * `useQuery`, `useInfiniteQuery`, `useMutation` and the query cache.
 */
export function create{api}Queries(client: Client, {settings_parameter}: {api}QueriesSettings = {{}}) {{
{idempotency}{keys}

return {{
keys,
{},
}};
}}

/** What `create{api}Queries` returns. */
export type {api}Queries = ReturnType<typeof create{api}Queries>;",
        members.join(",\n\n")
    )
}

fn member_sources(
    operation: &QueryOperation,
    api: &str,
    options: PiniaColadaQueriesOptions,
) -> Vec<String> {
    if operation.form == QueryForm::Mutation {
        return vec![mutation_source(operation, api, options)];
    }

    let plain = query_source(operation, api, options);

    if operation.names.infinite.is_none() {
        vec![plain]
    } else {
        vec![plain, infinite_source(operation, api, options)]
    }
}

fn query_source(
    operation: &QueryOperation,
    api: &str,
    options: PiniaColadaQueriesOptions,
) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let call = format!(
        "await runWithSignal(call, signal, (callWithSignal) => client.{}(request, callWithSignal))",
        names.base
    );
    let options_parameter =
        factory_options_parameter(operation, &format!("QueryCallerOptions<{types}>"));
    let result = result_expression(operation, &call, options.errors);
    let stale_time = stale_time_member(operation, options.stale_time);

    format!(
        r#"{}(request: {types}["request"], {options_parameter}) {{
const {{ call, ...callerOptions }} = options;

return defineQueryOptions<{types}["data"], {types}["error"]>({{
key: keys.{}(request),
query: async ({{ signal }}) => {result},
{stale_time}...callerOptions,
}});
}}"#,
        property_key(&names.options),
        names.base
    )
}

fn infinite_source(
    operation: &QueryOperation,
    api: &str,
    options: PiniaColadaQueriesOptions,
) -> String {
    let names = &operation.names;

    let Some(infinite) = &names.infinite else {
        return String::new();
    };

    let types = operation_type(operation, api);
    let call = format!(
        "await runWithSignal(call, signal, (callWithSignal) => client.{}(pageParam, callWithSignal))",
        names.base
    );
    let options_parameter =
        factory_options_parameter(operation, &format!("InfiniteQueryCallerOptions<{types}>"));
    let result = result_expression(operation, &call, options.errors);
    let next_page_constant = next_page_constant_name(operation);
    let stale_time = stale_time_member(operation, options.stale_time);

    format!(
        r#"{}(request: {types}["request"], {options_parameter}) {{
const {{ call, ...callerOptions }} = options;

return defineInfiniteQueryOptions<{types}["data"], {types}["error"], {types}["request"]>({{
key: keys.{}(request),
query: async ({{ pageParam, signal }}) => {result},
initialPageParam: request,
getNextPageParam: (lastPage, _pages, lastPageParam) => nextPageRequest({next_page_constant}, lastPageParam, lastPage),
{stale_time}...callerOptions,
}});
}}"#,
        property_key(&infinite.options),
        infinite.key
    )
}

fn mutation_source(
    operation: &QueryOperation,
    api: &str,
    options: PiniaColadaQueriesOptions,
) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let keyed_header = operation.idempotency_header_key.as_deref();
    let request = keyed_header.map_or_else(
        || "request".to_owned(),
        |header_key| {
            format!(
                "withIdempotencyKey(request, {}, () => idempotencyKeys.keyFor(context))",
                string_literal(header_key)
            )
        },
    );
    let context_parameter = if keyed_header.is_some() {
        ", context"
    } else {
        ""
    };
    let call = format!("await client.{}({request}, {{ ...call }})", names.base);
    let refreshed_resource = operation
        .resource
        .as_deref()
        .filter(|_| refreshes_resource(operation, options.invalidate));
    let cache_parameter = if refreshed_resource.is_some() {
        "queryCache: QueryCache, "
    } else {
        ""
    };
    let destructured = if refreshed_resource.is_some() {
        "{ call, onSuccess, ...callerOptions }"
    } else {
        "{ call, ...callerOptions }"
    };
    let on_success = refreshed_resource.map_or_else(String::new, |resource| {
        format!(
            "\nonSuccess: async (data, request, context) => {{\n// A failed refetch stays on its own query, so the write the server accepted still succeeds.\nawait Promise.allSettled(\nqueryCache\n.getEntries({{ key: keys.resource({}) }})\n.map((entry) => queryCache.invalidateQueries({{ key: entry.key, exact: true }})),\n);\nawait onSuccess?.(data, request, context);\n}},",
            string_literal(resource)
        )
    });
    let options_parameter = factory_options_parameter(
        operation,
        &format!("MutationCallerOptions<{types}, OnMutateResult>"),
    );
    let result = result_expression(operation, &call, options.errors);

    format!(
        r#"{}<OnMutateResult extends Record<string, unknown> = Record<never, never>>({cache_parameter}{options_parameter}) {{
const {destructured} = options;

return defineMutationOptions<{types}["data"], {types}["request"], {types}["error"], OnMutateResult>({{
mutation: async (request{context_parameter}) => {result},
...callerOptions,{on_success}
}});
}}"#,
        property_key(&names.options)
    )
}

/// The source of the Pinia Colada `queries.ts`.
#[must_use]
pub fn queries_module_source(
    plan: &QueryPlan,
    options: PiniaColadaQueriesOptions,
    root: &str,
    imports: &QueriesImports,
) -> String {
    let api = &plan.api_name;
    let forms = plan_forms(plan);
    let throws_errors = options.errors == FrontErrors::Throw;
    let refreshes_resources = plan
        .operations
        .iter()
        .any(|operation| refreshes_resource(operation, options.invalidate));

    let mut colada_names: Vec<&str> = Vec::new();

    if forms.infinite {
        colada_names.extend([
            "type DefineInfiniteQueryOptions",
            "defineInfiniteQueryOptions",
        ]);
    }

    if forms.mutation {
        colada_names.push("defineMutationOptions");
    }

    if forms.query {
        colada_names.extend(["type DefineQueryOptions", "defineQueryOptions"]);
    }

    colada_names.push("type EntryKey");

    if refreshes_resources {
        colada_names.push("type QueryCache");
    }

    if forms.mutation {
        colada_names.push("type UseMutationOptions");
    }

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

    runtime_names.push("keyRequest");

    if forms.query {
        runtime_names.push("runWithSignal");
    }

    if forms.infinite {
        runtime_names.extend(["type NextPageRule", "nextPageRequest"]);
    }

    runtime_names.extend(["type ClientResult", "type WithPlainHeaders"]);

    let client_names = if throws_errors {
        "type Client, ContractError"
    } else {
        "type Client"
    };
    let import_lines = [
        format!(
            "import {{ {} }} from \"{PINIA_COLADA_MODULE}\";",
            colada_names.join(", ")
        ),
        import_statement(ImportClause::Named(client_names), &imports.client),
        import_statement(
            ImportClause::Named(&runtime_names.join(", ")),
            &imports.runtime,
        ),
    ];
    let mut parts = vec![
        import_lines.join("\n"),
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

    parts.push(caller_option_types_source(forms));
    parts.push(settings_type_source(api));
    parts.push(resource_type_source(plan));
    parts.push(format!("const ROOT = {};", string_literal(root)));
    parts.extend(next_page_constants(&plan.operations));
    parts.push(factory_source(plan, options, forms.idempotency));

    parts.join("\n\n")
}
