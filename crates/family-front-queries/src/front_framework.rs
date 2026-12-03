//! The table row of a front framework: the modules it writes, what it calls a hook, and the query
//! libraries it offers (ADR 0021). A new framework with `TanStack Query` is one row, its hook-line
//! function and its import module.

use seampact_target::ArtefactId;

/// The artefact that switches the queries module on.
pub const QUERIES_ARTEFACT: ArtefactId = ArtefactId::new("queries");

/// The front runtime value that flattens an infinite query's pages.
pub const ITEMS_OF: &str = "itemsOf";

/// What a front framework sets, as data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrontFramework {
    /// The target's short id.
    pub id: &'static str,
    /// The module that holds the queries, without extension.
    pub queries_module: &'static str,
    /// The module that holds the hooks or composables, without extension.
    pub units_module: &'static str,
    /// What the framework calls one operation's use of a query, in the singular: `hook`.
    pub unit_noun: &'static str,
    /// The word that ends the factory's name, `create<Api><Suffix>`: `Hooks`.
    pub units_suffix: &'static str,
    /// The line a module starts with in a framework that needs one, as `"use client";`.
    pub client_directive: Option<&'static str>,
    /// The query libraries the framework offers.
    pub libraries: &'static [&'static str],
    /// The value with no query library: its units have no cache, so the cache switches and keys
    /// are refused.
    pub no_cache_library: &'static str,
}
