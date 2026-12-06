//! The angular target's options: the query library, which is required, the switches every front
//! target shares, and the opt-in `state`. Only `fetch` is generated yet: signal readers built on
//! Angular's `resource()`, with no cache. `state: ngrx` adds `NgRx` action groups and effects over
//! the service, `state: ngrx-signals` a Signal Store feature per operation.

use seampact_family_front_queries::{
    FrontQueryOptionsSpec, SwitchSettings, parse_front_query_options,
};
use seampact_json::{JsonObject, JsonValue};
use seampact_plan::target_options::{
    EnumeratedOption, FrontErrors, InfiniteMode, read_optional_enumerated_option,
};
use seampact_target::{Refusal, TargetFailure};

use crate::angular_framework::ANGULAR_LIBRARIES;
use crate::refusal_code::OPTIONS_STATE_INVALID;

const STATE_KEY: &str = "state";

/// The state library the generated code feeds, when the app opts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateLibrary {
    /// `NgRx` action groups and effects.
    Ngrx,
    /// `NgRx Signals` store features.
    NgrxSignals,
}

impl StateLibrary {
    /// The words of the `state` option with their libraries, in the order the options list them.
    pub const VALUES: &'static [(&'static str, Self)] =
        &[("ngrx", Self::Ngrx), ("ngrx-signals", Self::NgrxSignals)];

    /// The library as the options write it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ngrx => "ngrx",
            Self::NgrxSignals => "ngrx-signals",
        }
    }
}

/// The angular target's options, parsed by [`parse_angular_query_options`], which words each
/// refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AngularQueryOptions {
    /// Declared errors thrown, or returned as data.
    pub errors: FrontErrors,
    /// Whether a paged query gets an infinite query; plain fetch has none, so it reads as off.
    pub infinite: InfiniteMode,
    /// The state library the generated code feeds; absent, no state code is generated.
    pub state: Option<StateLibrary>,
}

const STATE_OPTION: EnumeratedOption<StateLibrary> =
    EnumeratedOption::new(STATE_KEY, StateLibrary::VALUES, OPTIONS_STATE_INVALID)
        .with_fix("Write 'state: ngrx' or 'state: ngrx-signals', or drop 'state'.");

const ANGULAR_OPTIONS_SPEC: FrontQueryOptionsSpec<Option<StateLibrary>, ()> =
    FrontQueryOptionsSpec {
        own_keys: &[STATE_KEY],
        read_own_options: read_state_option,
        refuse_unsupported_pairs: refuse_no_pairs,
    };

fn refuse_no_pairs(
    _query: (),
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
pub fn parse_angular_query_options(
    raw: Option<&JsonValue>,
) -> Result<AngularQueryOptions, TargetFailure> {
    let parsed = parse_front_query_options(raw, &ANGULAR_LIBRARIES, &ANGULAR_OPTIONS_SPEC)?;

    Ok(AngularQueryOptions {
        errors: parsed.switches.errors,
        infinite: parsed.switches.infinite,
        state: parsed.own,
    })
}

fn read_state_option(raw: &JsonObject, refusals: &mut Vec<Refusal>) -> Option<StateLibrary> {
    read_optional_enumerated_option(raw, &STATE_OPTION, refusals)
}
