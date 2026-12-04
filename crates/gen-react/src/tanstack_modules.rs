//! The `TanStack` Query modules of react (ADR 0021 "The generated API"): the library's queries
//! module over React's adapter, and its hooks module with React's `use*` lines.

use seampact_family_front_queries::{
    PlanForms, QueriesImports, TanstackAdapter, TanstackHooks, TanstackQueriesOptions,
    UnitsImports, tanstack_hooks_module_source, tanstack_queries_module_source,
};
use seampact_family_typescript::{property_key, string_literal};
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};

use crate::framework::REACT_FRAMEWORK;
use crate::options::ReactQueryOptions;

const TANSTACK_MODULE: &str = "@tanstack/react-query";

const REACT_QUERY: TanstackAdapter = TanstackAdapter {
    module: TANSTACK_MODULE,
    query_options_type: "UseQueryOptions",
    infinite_query_options_type: "UseInfiniteQueryOptions",
    mutation_options_type: "UseMutationOptions",
    entry_points: "`useQuery`, `useSuspenseQuery`, `prefetchQuery`",
    query_options_trailing_arguments: "",
    infinite_caller_omissions: &[],
    query_key_source: None,
};

const REACT_HOOKS: TanstackHooks = TanstackHooks {
    module: TANSTACK_MODULE,
    extra_imports: no_extra_imports,
    unit_sources: hook_sources,
};

/// The source of `queries.ts`.
pub(crate) fn queries_module_source(
    plan: &QueryPlan,
    options: &ReactQueryOptions,
    root: &str,
    imports: &QueriesImports,
) -> String {
    let queries_options = TanstackQueriesOptions {
        errors: options.errors,
        invalidate: options.invalidate,
        stale_time: options.stale_time,
    };

    tanstack_queries_module_source(plan, queries_options, root, imports, &REACT_QUERY)
}

/// The source of `hooks.ts`; `imports` holds the specifiers of the client and the queries module.
pub(crate) fn hooks_module_source(
    plan: &QueryPlan,
    options: &ReactQueryOptions,
    imports: &UnitsImports,
) -> String {
    tanstack_hooks_module_source(
        plan,
        &REACT_FRAMEWORK,
        &REACT_HOOKS,
        options.client_directive(),
        imports,
    )
}

fn no_extra_imports(_forms: PlanForms) -> Vec<String> {
    Vec::new()
}

fn options_parameter(operation: &QueryOperation, type_text: &str) -> String {
    if operation.needs_timeout {
        format!("options: WithRequiredCall<{type_text}>")
    } else {
        format!("options?: {type_text}")
    }
}

fn hook_sources(operation: &QueryOperation, api: &str) -> Vec<String> {
    let names = &operation.names;
    let types = format!("{api}Operations[{}]", string_literal(&names.base));
    let hook = property_key(&names.hook);

    if operation.form == QueryForm::Mutation {
        let parameter = options_parameter(
            operation,
            &format!("MutationCallerOptions<{types}, OnMutateResult>"),
        );

        return vec![format!(
            "{hook}: <OnMutateResult = unknown>({parameter}) => useMutation(queries.{}(options)),",
            names.options
        )];
    }

    let query_parameter =
        options_parameter(operation, &format!("QueryCallerOptions<{types}, Selected>"));
    let plain = format!(
        "{hook}: <Selected = {types}[\"data\"]>(request: {types}[\"request\"], {query_parameter}) => useQuery(queries.{}(request, options)),",
        names.options
    );

    let Some(infinite) = &names.infinite else {
        return vec![plain];
    };

    let infinite_parameter = options_parameter(
        operation,
        &format!("InfiniteQueryCallerOptions<{types}, Selected>"),
    );

    vec![
        plain,
        format!(
            "{}: <Selected = InfiniteData<{types}[\"data\"], {types}[\"request\"]>>(request: {types}[\"request\"], {infinite_parameter}) => useInfiniteQuery(queries.{}(request, options)),",
            property_key(&infinite.hook),
            infinite.options
        ),
    ]
}
