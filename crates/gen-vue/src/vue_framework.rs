//! The vue row of the front frameworks' table: the modules it writes, its libraries, and the
//! plain fetch that has no cache.

use seampact_family_front_queries::FrontFramework;

use crate::options::QueryLibrary;

/// The library with no cache: its composables are plain `ref` and `watch`.
const NO_CACHE_LIBRARY: QueryLibrary = QueryLibrary::Fetch;

/// What vue sets as data: `queries.ts`, `composables.ts`, no client directive.
pub const VUE_FRAMEWORK: FrontFramework = FrontFramework {
    id: "vue",
    queries_module: "queries",
    units_module: "composables",
    unit_noun: "composable",
    units_suffix: "Composables",
    client_directive: None,
    libraries: &[
        QueryLibrary::Tanstack.name(),
        QueryLibrary::PiniaColada.name(),
        QueryLibrary::Fetch.name(),
    ],
    no_cache_library: NO_CACHE_LIBRARY.name(),
};
