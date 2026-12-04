//! The vue target's options: the query library, which is required, and the switches every front
//! target shares. Vue has no `"use client"` line and refuses no pair. `fetch` is no library:
//! composables built on Vue's own `ref` and `watch`, with no cache.

use seampact_diagnostics::InternalError;
use seampact_family_front_queries::{
    FrontQueryOptionsSpec, SwitchSettings, parse_front_query_options,
};
use seampact_json::{JsonObject, JsonValue};
use seampact_plan::target_options::{FrontErrors, InfiniteMode, InvalidateMode, StaleTimeMode};
use seampact_target::{Refusal, TargetFailure};
use serde::Deserialize;

use crate::vue_framework::VUE_FRAMEWORK;

/// The query libraries the vue target offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QueryLibrary {
    /// `TanStack Query`.
    Tanstack,
    /// Pinia Colada.
    PiniaColada,
    /// Plain fetch, with no cache.
    Fetch,
}

impl QueryLibrary {
    /// Every library, in the order the options list them.
    pub const ALL: [Self; 3] = [Self::Tanstack, Self::PiniaColada, Self::Fetch];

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

/// The vue target's options, parsed.
///
/// `Deserialize` is the trait bound of a target definition's options; the options are read by
/// [`parse_vue_query_options`], which words each refusal.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VueQueryOptions {
    /// The query library.
    pub query: QueryLibrary,
    /// Declared errors thrown, or returned as data.
    #[serde(default)]
    pub errors: FrontErrors,
    /// What a mutation invalidates.
    #[serde(default)]
    pub invalidate: InvalidateMode,
    /// How long a query stays fresh.
    #[serde(default)]
    pub stale_time: StaleTimeMode,
    /// Whether a paged query gets an infinite query.
    #[serde(default)]
    pub infinite: InfiniteMode,
    /// The first key segment; the api id when absent.
    #[serde(skip)]
    pub keys_root: Option<String>,
}

const VUE_OPTIONS_SPEC: FrontQueryOptionsSpec<()> = FrontQueryOptionsSpec {
    own_keys: &[],
    read_own_options: read_no_own_options,
    refuse_unsupported_pairs: refuse_no_pairs,
};

fn read_no_own_options(_raw: &JsonObject, _refusals: &mut Vec<Refusal>) {}

fn refuse_no_pairs(
    _query: &str,
    _switches: SwitchSettings,
    _keys_root: Option<&str>,
) -> Vec<Refusal> {
    Vec::new()
}

/// Parses the options, every unknown key or value and a missing `query` refused by name.
///
/// # Errors
///
/// The refusals of the options, all at once; [`TargetFailure::Internal`] when the parsed library
/// is not one the target lists.
pub fn parse_vue_query_options(raw: Option<&JsonValue>) -> Result<VueQueryOptions, TargetFailure> {
    let parsed = parse_front_query_options(raw, &VUE_FRAMEWORK, &VUE_OPTIONS_SPEC)?;
    let query = QueryLibrary::ALL
        .into_iter()
        .find(|library| library.name() == parsed.query)
        .ok_or_else(|| {
            InternalError::new(format!(
                "the parsed query library '{}' is not one of the vue target's",
                parsed.query
            ))
        })?;

    Ok(VueQueryOptions {
        query,
        errors: parsed.switches.errors,
        invalidate: parsed.switches.invalidate,
        stale_time: parsed.switches.stale_time,
        infinite: parsed.switches.infinite,
        keys_root: parsed.keys_root,
    })
}
