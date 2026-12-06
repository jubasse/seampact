//! The vue row of the front frameworks' table: the modules it writes, and its libraries with the
//! plain fetch that has no cache.

use seampact_family_front_queries::{FrontFramework, QueryLibraries};

use crate::options::QueryLibrary;

/// What vue sets as data: `queries.ts`, `composables.ts`, no client directive.
pub const VUE_FRAMEWORK: FrontFramework = FrontFramework {
    id: "vue",
    queries_module: "queries",
    units_module: "composables",
    unit_noun: "composable",
    units_suffix: "Composables",
    client_directive: None,
};

/// The libraries of vue; `fetch` has no cache: its composables are plain `ref` and `watch`.
pub const VUE_LIBRARIES: QueryLibraries<QueryLibrary> = QueryLibraries {
    values: QueryLibrary::VALUES,
    uncached: QueryLibrary::Fetch.name(),
};
