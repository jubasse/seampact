//! The react framework row of the front queries library.

use seampact_family_front_queries::{FrontFramework, QueryLibraries};

use crate::options::QueryLibrary;

/// The line a React module with hooks starts with for a React Server Components toolchain.
pub(crate) const CLIENT_DIRECTIVE: &str = "\"use client\";";

/// The module that holds the queries, without extension.
pub(crate) const QUERIES_MODULE: &str = "queries";

/// The module that holds the hooks, without extension.
pub(crate) const HOOKS_MODULE: &str = "hooks";

/// What react sets of a front framework: `hooks.ts` over `queries.ts` and a `use client` line.
pub(crate) const REACT_FRAMEWORK: FrontFramework = FrontFramework {
    id: "react",
    queries_module: QUERIES_MODULE,
    units_module: HOOKS_MODULE,
    unit_noun: "hook",
    units_suffix: "Hooks",
    client_directive: Some(CLIENT_DIRECTIVE),
};

/// The four query libraries of react, `fetch` being no library.
pub(crate) const REACT_LIBRARIES: QueryLibraries<QueryLibrary> = QueryLibraries {
    values: QueryLibrary::VALUES,
    uncached: QueryLibrary::Fetch.as_str(),
};
