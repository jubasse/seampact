//! The `queries.ts` of one api for `TanStack Query`, shared with the other front targets. The
//! caller options are built on Vue Query's plain option types, which `queryOptions` and its
//! siblings take; a reactive request or option goes through the composables' getters. Vue Query
//! unwraps the refs of a key type, which its `readonly unknown[]` key does not survive, so the
//! module declares the key segments it uses; the infinite caller options leave out `initialData`,
//! whose union the infinite overloads refuse.

use seampact_family_front_queries::{
    QueriesImports, TanstackAdapter, TanstackQueriesOptions, tanstack_queries_module_source,
};
use seampact_plan::queries::QueryPlan;

const VUE_QUERY: TanstackAdapter = TanstackAdapter {
    module: "@tanstack/vue-query",
    query_options_type: "QueryOptions",
    infinite_query_options_type: "InfiniteQueryObserverOptions",
    mutation_options_type: "MutationOptions",
    entry_points: "`useQuery`, `useInfiniteQuery`, `prefetchQuery`",
    query_options_trailing_arguments: ", Operation[\"data\"], QueryKey",
    infinite_caller_omissions: &["initialData"],
    query_key_source: Some(
        "/** A query key: the root, the resource, the operation id and the key request, or the caller's own segments. */\nexport type QueryKey = readonly (string | Readonly<Record<string, unknown>> | undefined)[];",
    ),
};

/// The source of `queries.ts`.
#[must_use]
pub fn queries_module_source(
    plan: &QueryPlan,
    options: TanstackQueriesOptions,
    root: &str,
    imports: &QueriesImports,
) -> String {
    tanstack_queries_module_source(plan, options, root, imports, &VUE_QUERY)
}
