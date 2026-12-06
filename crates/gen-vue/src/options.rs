//! The vue target's options: the query library, which is required, and the switches every front
//! target shares. Vue has no `"use client"` line and refuses no pair. `fetch` is no library:
//! composables built on Vue's own `ref` and `watch`, with no cache.

use seampact_family_front_queries::{
    FrontQueryOptionsSpec, SwitchSettings, parse_front_query_options,
};
use seampact_json::{JsonObject, JsonValue};
use seampact_plan::target_options::{FrontErrors, InfiniteMode, InvalidateMode, StaleTimeMode};
use seampact_target::{Refusal, TargetFailure};

use crate::vue_framework::VUE_LIBRARIES;

/// The query libraries the vue target offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryLibrary {
    /// `TanStack Query`.
    Tanstack,
    /// Pinia Colada.
    PiniaColada,
    /// Plain fetch, with no cache.
    Fetch,
}

impl QueryLibrary {
    /// The words of the `query` option with their libraries, in the order the options list them.
    pub const VALUES: &'static [(&'static str, Self)] = &[
        ("tanstack", Self::Tanstack),
        ("pinia-colada", Self::PiniaColada),
        ("fetch", Self::Fetch),
    ];

    /// The library as the options write it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Tanstack => "tanstack",
            Self::PiniaColada => "pinia-colada",
            Self::Fetch => "fetch",
        }
    }
}

/// The vue target's options, parsed by [`parse_vue_query_options`], which words each refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VueQueryOptions {
    /// The query library.
    pub query: QueryLibrary,
    /// Declared errors thrown, or returned as data.
    pub errors: FrontErrors,
    /// What a mutation invalidates.
    pub invalidate: InvalidateMode,
    /// How long a query stays fresh.
    pub stale_time: StaleTimeMode,
    /// Whether a paged query gets an infinite query.
    pub infinite: InfiniteMode,
    /// The first key segment; the api id when absent.
    pub keys_root: Option<String>,
}

const VUE_OPTIONS_SPEC: FrontQueryOptionsSpec<(), QueryLibrary> = FrontQueryOptionsSpec {
    own_keys: &[],
    read_own_options: read_no_own_options,
    refuse_unsupported_pairs: refuse_no_pairs,
};

fn read_no_own_options(_raw: &JsonObject, _refusals: &mut Vec<Refusal>) {}

fn refuse_no_pairs(
    _query: QueryLibrary,
    _switches: SwitchSettings,
    _keys_root: Option<&str>,
) -> Vec<Refusal> {
    Vec::new()
}

/// Parses the options, every unknown key or value and a missing `query` refused by name.
///
/// # Errors
///
/// The refusals of the options, all at once.
pub fn parse_vue_query_options(raw: Option<&JsonValue>) -> Result<VueQueryOptions, TargetFailure> {
    let parsed = parse_front_query_options(raw, &VUE_LIBRARIES, &VUE_OPTIONS_SPEC)?;

    Ok(VueQueryOptions {
        query: parsed.query,
        errors: parsed.switches.errors,
        invalidate: parsed.switches.invalidate,
        stale_time: parsed.switches.stale_time,
        infinite: parsed.switches.infinite,
        keys_root: parsed.keys_root,
    })
}
