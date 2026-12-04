//! The angular row of the front frameworks' table: the modules it writes, and its one library,
//! plain fetch, which has no cache.

use seampact_family_front_queries::FrontFramework;

/// The only query library: signal readers built on Angular's `resource()`, with no cache.
pub const FETCH_LIBRARY: &str = "fetch";

/// What angular sets as data: `queries.ts` and the `service.ts` in the units' place, no client
/// directive.
pub const ANGULAR_FRAMEWORK: FrontFramework = FrontFramework {
    id: "angular",
    queries_module: "queries",
    units_module: "service",
    unit_noun: "member",
    units_suffix: "Api",
    client_directive: None,
    libraries: &[FETCH_LIBRARY],
    no_cache_library: FETCH_LIBRARY,
};
