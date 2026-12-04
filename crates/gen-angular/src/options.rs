//! The angular target's options: the query library, which is required, the switches every front
//! target shares, and the opt-in `state`. Only `fetch` is generated yet: signal readers built on
//! Angular's `resource()`, with no cache. `state: ngrx` adds `NgRx` action groups and effects over
//! the service, `state: ngrx-signals` a Signal Store feature per operation.

use seampact_diagnostics::InternalError;
use seampact_family_front_queries::{
    FrontQueryOptionsSpec, SwitchSettings, parse_front_query_options,
};
use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_plan::target_options::{FrontErrors, InfiniteMode};
use seampact_target::{IrLocation, Refusal, TargetFailure};
use serde::Deserialize;

use crate::angular_framework::{ANGULAR_FRAMEWORK, FETCH_LIBRARY};
use crate::refusal_code::OPTIONS_STATE_INVALID;

const STATE_KEY: &str = "state";

/// The state library the generated code feeds, when the app opts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StateLibrary {
    /// `NgRx` action groups and effects.
    Ngrx,
    /// `NgRx Signals` store features.
    NgrxSignals,
}

impl StateLibrary {
    /// Every state library, in the order the options list them.
    pub const ALL: [Self; 2] = [Self::Ngrx, Self::NgrxSignals];

    /// The library as the options write it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ngrx => "ngrx",
            Self::NgrxSignals => "ngrx-signals",
        }
    }
}

/// The angular target's options, parsed.
///
/// `Deserialize` is the trait bound of a target definition's options; the options are read by
/// [`parse_angular_query_options`], which words each refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AngularQueryOptions {
    /// Declared errors thrown, or returned as data.
    #[serde(default)]
    pub errors: FrontErrors,
    /// Whether a paged query gets an infinite query; plain fetch has none, so it reads as off.
    #[serde(default)]
    pub infinite: InfiniteMode,
    /// The state library the generated code feeds; absent, no state code is generated.
    #[serde(default)]
    pub state: Option<StateLibrary>,
}

const ANGULAR_OPTIONS_SPEC: FrontQueryOptionsSpec<Option<StateLibrary>> = FrontQueryOptionsSpec {
    own_keys: &[STATE_KEY],
    read_own_options: read_state_option,
    refuse_unsupported_pairs: refuse_no_pairs,
};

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
/// is not the one the target lists.
pub fn parse_angular_query_options(
    raw: Option<&JsonValue>,
) -> Result<AngularQueryOptions, TargetFailure> {
    // Absent options read as `{}`, so a missing `query` is refused by its own code.
    let absent = JsonValue::object([]);
    let parsed = parse_front_query_options(
        Some(raw.unwrap_or(&absent)),
        &ANGULAR_FRAMEWORK,
        &ANGULAR_OPTIONS_SPEC,
    )?;

    if parsed.query != FETCH_LIBRARY {
        return Err(InternalError::new(format!(
            "the parsed query library '{}' is not the angular target's",
            parsed.query
        ))
        .into());
    }

    Ok(AngularQueryOptions {
        errors: parsed.switches.errors,
        infinite: parsed.switches.infinite,
        state: parsed.own,
    })
}

fn read_state_option(raw: &JsonObject, refusals: &mut Vec<Refusal>) -> Option<StateLibrary> {
    let value = raw.get(STATE_KEY)?;
    let known = StateLibrary::ALL
        .into_iter()
        .find(|state| value.as_text() == Some(state.name()));

    if known.is_some() {
        return known;
    }

    let listed: Vec<&str> = StateLibrary::ALL.iter().map(|state| state.name()).collect();

    refusals.push(
        Refusal::new(
            OPTIONS_STATE_INVALID,
            format!(
                "The option 'state' is {}, not one of {}.",
                stringify_json(value),
                listed.join(", ")
            ),
            "Write 'state: ngrx' or 'state: ngrx-signals', or drop 'state'.",
        )
        .with_member(IrLocation::root().below(&[STATE_KEY]).member),
    );

    None
}
