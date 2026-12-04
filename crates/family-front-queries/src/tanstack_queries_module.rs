//! The `queries.ts` of one api for `TanStack Query`, shared by the front targets (ADR 0021 "The
//! generated API"): the types each operation reads from the client, the caller option types, and
//! `create<Api>Queries`, which returns `keys` and an options factory per operation. It imports no
//! hook, so server code prefetches with it.

use seampact_family_typescript::{ImportClause, import_statement, property_key, string_literal};
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::target_options::{FrontErrors, InvalidateMode, StaleTimeMode};

use crate::operation_sources::{
    CONTRACT_ERROR_GUARD, ErrorMember, QueriesImports, REQUIRED_CALL_TYPE,
    factory_options_parameter, keys_object_source, next_page_constant_name, next_page_constants,
    operation_type, operation_types_source, plan_forms, resource_type_source, result_expression,
    settings_type_source, stale_time_member,
};

/// The options the `TanStack Query` queries module reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TanstackQueriesOptions {
    /// Declared errors thrown, or returned as data.
    pub errors: FrontErrors,
    /// What a mutation invalidates.
    pub invalidate: InvalidateMode,
    /// How long a query stays fresh.
    pub stale_time: StaleTimeMode,
}

/// What differs between the framework adapters of `TanStack Query`: the package, the option types
/// the caller options are built on (each taking the same type parameters as React's
/// `UseQueryOptions`, `UseInfiniteQueryOptions` and `UseMutationOptions`), and the entry points
/// the factory's comment names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TanstackAdapter {
    /// The package the adapter imports from.
    pub module: &'static str,
    /// The adapter's query options type.
    pub query_options_type: &'static str,
    /// The adapter's infinite query options type.
    pub infinite_query_options_type: &'static str,
    /// The adapter's mutation options type.
    pub mutation_options_type: &'static str,
    /// The entry points the factory's comment names.
    pub entry_points: &'static str,
    /// The type arguments the query option type takes after the data, error and selected data,
    /// as source.
    pub query_options_trailing_arguments: &'static str,
    /// The option keys the infinite caller options leave out beyond those the factory sets.
    pub infinite_caller_omissions: &'static [&'static str],
    /// The key type declared in the module, when the library's own `QueryKey` does not fit its
    /// option types.
    pub query_key_source: Option<&'static str>,
}

const CALL_OPTION: &str = "readonly call?: Operation[\"call\"]";

/// The source of the `TanStack Query` `queries.ts`.
#[must_use]
pub fn tanstack_queries_module_source(
    plan: &QueryPlan,
    options: TanstackQueriesOptions,
    root: &str,
    imports: &QueriesImports,
    adapter: &TanstackAdapter,
) -> String {
    let api = &plan.api_name;
    let operations = &plan.operations;
    let forms = plan_forms(plan);
    let throws_errors = options.errors == FrontErrors::Throw;

    let mut tanstack_names: Vec<String> = Vec::new();

    if forms.infinite {
        tanstack_names.push("type InfiniteData".to_owned());
        tanstack_names.push("infiniteQueryOptions".to_owned());
        tanstack_names.push(format!("type {}", adapter.infinite_query_options_type));
    }

    if forms.mutation {
        tanstack_names.push("mutationOptions".to_owned());
        tanstack_names.push(format!("type {}", adapter.mutation_options_type));
    }

    if adapter.query_key_source.is_none() {
        tanstack_names.push("type QueryKey".to_owned());
    }

    if forms.query {
        tanstack_names.push("queryOptions".to_owned());
        tanstack_names.push(format!("type {}", adapter.query_options_type));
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
    let mut parts = vec![
        [
            import_statement(
                ImportClause::Named(&tanstack_names.join(", ")),
                adapter.module,
            ),
            import_statement(ImportClause::Named(client_names), &imports.client),
            import_statement(
                ImportClause::Named(&runtime_names.join(", ")),
                &imports.runtime,
            ),
        ]
        .join("\n"),
        operation_types_source(api, operations, options.errors, ErrorMember::PerOperation),
    ];

    if throws_errors {
        parts.push(CONTRACT_ERROR_GUARD.to_owned());
    }

    if let Some(query_key_source) = adapter.query_key_source {
        parts.push(query_key_source.to_owned());
    }

    parts.push(caller_option_types_source(
        forms.query,
        forms.infinite,
        forms.mutation,
        adapter,
    ));
    parts.push(settings_type_source(api));
    parts.push(resource_type_source(plan));
    parts.push(format!("const ROOT = {};", string_literal(root)));
    parts.extend(next_page_constants(operations));
    parts.push(factory_source(plan, options, forms.idempotency, adapter));

    parts.join("\n\n")
}

fn caller_option_types_source(
    has_query: bool,
    has_infinite: bool,
    has_mutation: bool,
    adapter: &TanstackAdapter,
) -> String {
    let mut sources: Vec<String> = Vec::new();

    if has_query {
        sources.push(format!(
            r#"/** The caller's query options, spread after the generated ones; `call` passes the client's call options. */
export type QueryCallerOptions<Operation extends AnyOperationTypes, Selected = Operation["data"]> = Omit<{}<Operation["data"], Operation["error"], Selected{}>, "queryFn" | "queryKey"> & {{
readonly queryKey?: QueryKey;
{CALL_OPTION};
}};"#,
            adapter.query_options_type, adapter.query_options_trailing_arguments
        ));
    }

    if has_infinite {
        let omitted_keys: Vec<String> = adapter
            .infinite_caller_omissions
            .iter()
            .map(|key| format!(" | {}", string_literal(key)))
            .collect();
        let omissions = omitted_keys.concat();
        let infinite_options = format!(
            r#"{}<Operation["data"], Operation["error"], Selected, QueryKey, Operation["request"]>"#,
            adapter.infinite_query_options_type
        );

        sources.push(format!(
            r#"/** The caller's infinite query options; the pages start from the request and follow the contract's page facts unless the caller sets them. */
export type InfiniteQueryCallerOptions<Operation extends AnyOperationTypes, Selected = InfiniteData<Operation["data"], Operation["request"]>> = Omit<{infinite_options}, "queryFn" | "queryKey" | "initialPageParam" | "getNextPageParam"{omissions}> & Partial<Pick<{infinite_options}, "initialPageParam" | "getNextPageParam">> & {{
readonly queryKey?: QueryKey;
{CALL_OPTION};
}};"#
        ));
    }

    if has_mutation {
        sources.push(format!(
            r#"/** The caller's mutation options; its `onSuccess` runs after the generated invalidation. */
export type MutationCallerOptions<Operation extends AnyOperationTypes, OnMutateResult = unknown> = Omit<{}<Operation["data"], Operation["error"], Operation["request"], OnMutateResult>, "mutationFn"> & {{
{CALL_OPTION};
}};"#,
            adapter.mutation_options_type
        ));
    }

    sources.push(REQUIRED_CALL_TYPE.to_owned());

    sources.join("\n\n")
}

fn factory_source(
    plan: &QueryPlan,
    options: TanstackQueriesOptions,
    has_idempotency: bool,
    adapter: &TanstackAdapter,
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

    format!(
        r"/**
 * The api's keys and, per operation, its query, infinite query or mutation options over `client`, for
 * {} and the other TanStack Query entry points.
 */
export function create{api}Queries(client: Client, {settings_parameter}: {api}QueriesSettings = {{}}) {{
{idempotency}{}

return {{
keys,
{},
}};
}}

/** What `create{api}Queries` returns. */
export type {api}Queries = ReturnType<typeof create{api}Queries>;",
        adapter.entry_points,
        keys_object_source(plan, None),
        members.join(",\n\n")
    )
}

fn member_sources(
    operation: &QueryOperation,
    api: &str,
    options: TanstackQueriesOptions,
) -> Vec<String> {
    if operation.form == QueryForm::Mutation {
        return vec![mutation_source(operation, api, options)];
    }

    let plain = query_source(operation, api, options);

    if operation.names.infinite.is_none() {
        return vec![plain];
    }

    vec![plain, infinite_source(operation, api, options)]
}

fn query_source(operation: &QueryOperation, api: &str, options: TanstackQueriesOptions) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let call = format!(
        "await runWithSignal(call, signal, (callWithSignal) => client.{}(request, callWithSignal))",
        names.base
    );

    format!(
        r#"{}<Selected = {types}["data"]>(request: {types}["request"], {}) {{
const {{ call, ...callerOptions }} = options;

return queryOptions<{types}["data"], {types}["error"], Selected, QueryKey>({{
queryKey: keys.{}(request),
queryFn: async ({{ signal }}) => {},
{}...callerOptions,
}});
}}"#,
        property_key(&names.options),
        factory_options_parameter(operation, &format!("QueryCallerOptions<{types}, Selected>")),
        names.base,
        result_expression(operation, &call, options.errors),
        stale_time_member(operation, options.stale_time)
    )
}

fn infinite_source(
    operation: &QueryOperation,
    api: &str,
    options: TanstackQueriesOptions,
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

    format!(
        r#"{}<Selected = InfiniteData<{types}["data"], {types}["request"]>>(request: {types}["request"], {}) {{
const {{ call, ...callerOptions }} = options;

return infiniteQueryOptions<{types}["data"], {types}["error"], Selected, QueryKey, {types}["request"]>({{
queryKey: keys.{}(request),
queryFn: async ({{ pageParam, signal }}) => {},
initialPageParam: request,
getNextPageParam: (lastPage, _pages, lastPageParam) => nextPageRequest({}, lastPageParam, lastPage),
{}...callerOptions,
}});
}}"#,
        property_key(&infinite.options),
        factory_options_parameter(
            operation,
            &format!("InfiniteQueryCallerOptions<{types}, Selected>")
        ),
        infinite.key,
        result_expression(operation, &call, options.errors),
        next_page_constant_name(operation),
        stale_time_member(operation, options.stale_time)
    )
}

fn mutation_source(
    operation: &QueryOperation,
    api: &str,
    options: TanstackQueriesOptions,
) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let request = match &operation.idempotency_header_key {
        None => "request".to_owned(),
        Some(header_key) => format!(
            "withIdempotencyKey(request, {}, () => idempotencyKeys.keyFor(context))",
            string_literal(header_key)
        ),
    };
    let context_parameter = if operation.idempotency_header_key.is_none() {
        ""
    } else {
        ", context"
    };
    let call = format!("await client.{}({request}, {{ ...call }})", names.base);
    let invalidated_resource = operation
        .resource
        .as_ref()
        .filter(|_| options.invalidate == InvalidateMode::Resource);
    let destructured = if invalidated_resource.is_some() {
        "{ call, onSuccess, ...callerOptions }"
    } else {
        "{ call, ...callerOptions }"
    };
    let on_success = invalidated_resource.map_or_else(String::new, |resource| {
        format!(
            r"
onSuccess: async (data, request, onMutateResult, context) => {{
await context.client.invalidateQueries({{ queryKey: keys.resource({}) }});
await onSuccess?.(data, request, onMutateResult, context);
}},",
            string_literal(resource)
        )
    });

    format!(
        r#"{}<OnMutateResult = unknown>({}) {{
const {destructured} = options;

return mutationOptions<{types}["data"], {types}["error"], {types}["request"], OnMutateResult>({{
mutationFn: async (request{context_parameter}) => {},
...callerOptions,{on_success}
}});
}}"#,
        property_key(&names.options),
        factory_options_parameter(
            operation,
            &format!("MutationCallerOptions<{types}, OnMutateResult>")
        ),
        result_expression(operation, &call, options.errors)
    )
}
