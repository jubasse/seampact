//! The react target's options (ADR 0021 "Options, artefacts and their defaults"): the query
//! library, which is required, the switches every front target shares, and the `"use client"`
//! line, React's own.

use seampact_family_front_queries::{
    FrontQueryOptions, FrontQueryOptionsSpec, SwitchSettings, parse_front_query_options,
};
use seampact_json::{JsonObject, JsonValue};
use seampact_plan::target_options::{
    EnumeratedOption, FrontErrors, InfiniteMode, InvalidateMode, StaleTimeMode,
    read_enumerated_option,
};
use seampact_target::{IrLocation, Refusal, TargetFailure};

use crate::framework::{CLIENT_DIRECTIVE, REACT_LIBRARIES};
use crate::refusal_code;
use seampact_family_front_queries::refusal_code as front_refusal_code;

const USE_CLIENT_DIRECTIVE_KEY: &str = "useClientDirective";
const KEYS_KEY: &str = "keys";
const ROOT_KEY: &str = "root";

/// The libraries `staleTime: contract` has no per-query place in (ADR 0021 "SWR", "RTK Query").
const NO_STALE_TIME: [QueryLibrary; 2] = [QueryLibrary::Swr, QueryLibrary::Rtk];

const USE_CLIENT_DIRECTIVE_OPTION: EnumeratedOption<UseClientDirective> = EnumeratedOption::new(
    USE_CLIENT_DIRECTIVE_KEY,
    UseClientDirective::VALUES,
    refusal_code::OPTIONS_USE_CLIENT_DIRECTIVE_INVALID,
);

/// The query library of the hooks; `fetch` is no library: hooks built on React's own state and
/// effects, with no cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QueryLibrary {
    /// `TanStack` Query.
    Tanstack,
    /// SWR.
    Swr,
    /// RTK Query.
    Rtk,
    /// Plain fetch.
    Fetch,
}

impl QueryLibrary {
    /// The words of the `query` option with their libraries, in the order the options list them.
    pub(crate) const VALUES: &'static [(&'static str, Self)] = &[
        ("tanstack", Self::Tanstack),
        ("swr", Self::Swr),
        ("rtk", Self::Rtk),
        ("fetch", Self::Fetch),
    ];

    /// The library as the options write it.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Tanstack => "tanstack",
            Self::Swr => "swr",
            Self::Rtk => "rtk",
            Self::Fetch => "fetch",
        }
    }
}

/// Whether a hooks module starts with `"use client"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum UseClientDirective {
    /// The module starts with the line (the default).
    #[default]
    On,
    /// The module starts with no line.
    Off,
}

impl UseClientDirective {
    const VALUES: &'static [(&'static str, Self)] = &[("on", Self::On), ("off", Self::Off)];
}

/// The `keys` option: only its `root` member exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeysOption {
    /// The first segment of every key.
    pub(crate) root: String,
}

/// The react target's parsed options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactQueryOptions {
    pub(crate) query: QueryLibrary,
    pub(crate) errors: FrontErrors,
    pub(crate) invalidate: InvalidateMode,
    pub(crate) stale_time: StaleTimeMode,
    pub(crate) infinite: InfiniteMode,
    pub(crate) use_client_directive: UseClientDirective,
    pub(crate) keys: Option<KeysOption>,
}

impl ReactQueryOptions {
    /// The first key segment when the options rename it.
    pub(crate) fn keys_root(&self) -> Option<&str> {
        self.keys.as_ref().map(|keys| keys.root.as_str())
    }

    /// The line a module with hooks starts with, when the options ask for one.
    pub(crate) fn client_directive(&self) -> Option<&'static str> {
        (self.use_client_directive == UseClientDirective::On).then_some(CLIENT_DIRECTIVE)
    }
}

#[derive(Debug, Clone, Copy)]
struct ReactOwnOptions {
    use_client_directive: UseClientDirective,
}

/// Parses the options, every unknown key or value, a missing `query` and each unsupported pair
/// refused by name.
///
/// # Errors
///
/// Every refusal at once.
pub(crate) fn parse_react_query_options(
    raw: Option<&JsonValue>,
) -> Result<ReactQueryOptions, TargetFailure> {
    let spec = FrontQueryOptionsSpec {
        own_keys: &[USE_CLIENT_DIRECTIVE_KEY],
        read_own_options,
        refuse_unsupported_pairs,
    };
    let FrontQueryOptions {
        query,
        switches,
        own,
        keys_root,
    } = parse_front_query_options(raw, &REACT_LIBRARIES, &spec)?;

    Ok(ReactQueryOptions {
        query,
        errors: switches.errors,
        invalidate: switches.invalidate,
        stale_time: switches.stale_time,
        infinite: switches.infinite,
        use_client_directive: own.use_client_directive,
        keys: keys_root.map(|root| KeysOption { root }),
    })
}

fn read_own_options(raw: &JsonObject, refusals: &mut Vec<Refusal>) -> ReactOwnOptions {
    ReactOwnOptions {
        use_client_directive: read_enumerated_option(raw, &USE_CLIENT_DIRECTIVE_OPTION, refusals),
    }
}

fn refuse_unsupported_pairs(
    library: QueryLibrary,
    switches: SwitchSettings,
    keys_root: Option<&str>,
) -> Vec<Refusal> {
    let mut refusals: Vec<Refusal> = Vec::new();
    let query = library.as_str();

    if switches.stale_time == StaleTimeMode::Contract && NO_STALE_TIME.contains(&library) {
        refusals.push(
            Refusal::new(
                front_refusal_code::OPTIONS_STALE_TIME_UNSUPPORTED,
                format!(
                    "The option 'staleTime: contract' has no per-query place with 'query: {query}'."
                ),
                "Drop 'staleTime: contract', or set the library's own freshness setting in the app.",
            )
            .with_member(IrLocation::root().below(&["staleTime"]).member),
        );
    }

    if keys_root.is_some() && library == QueryLibrary::Rtk {
        refusals.push(
            Refusal::new(
                front_refusal_code::OPTIONS_KEYS_ROOT_UNSUPPORTED,
                "The option 'keys.root' has no meaning with 'query: rtk': RTK Query has no keys.",
                "Drop 'keys.root'.",
            )
            .with_member(IrLocation::root().below(&[KEYS_KEY, ROOT_KEY]).member),
        );
    }

    refusals
}

#[cfg(test)]
mod tests {
    use seampact_json::JsonValue;
    use serde_json::json;

    use super::*;

    fn raw(value: &serde_json::Value) -> Result<JsonValue, Box<dyn std::error::Error>> {
        Ok(JsonValue::try_from(value.clone())?)
    }

    fn parsed(value: &serde_json::Value) -> Result<ReactQueryOptions, Box<dyn std::error::Error>> {
        Ok(parse_react_query_options(Some(&raw(value)?))?)
    }

    fn refusal_codes(value: &serde_json::Value) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        match parse_react_query_options(Some(&raw(value)?)) {
            Err(TargetFailure::Refused(refused)) => {
                Ok(refused.0.into_iter().map(|refusal| refusal.code).collect())
            }
            other => Err(format!("expected refusals, got {other:?}").into()),
        }
    }

    #[test]
    fn only_query_is_required_and_every_switch_has_its_default()
    -> Result<(), Box<dyn std::error::Error>> {
        let options = parsed(&json!({ "query": "tanstack" }))?;

        assert_eq!(options.query, QueryLibrary::Tanstack);
        assert_eq!(options.errors, FrontErrors::Throw);
        assert_eq!(options.invalidate, InvalidateMode::Resource);
        assert_eq!(options.stale_time, StaleTimeMode::Off);
        assert_eq!(options.infinite, InfiniteMode::On);
        assert_eq!(options.use_client_directive, UseClientDirective::On);
        assert_eq!(options.keys_root(), None);

        Ok(())
    }

    #[test]
    fn every_switch_and_keys_root_are_read() -> Result<(), Box<dyn std::error::Error>> {
        let options = parsed(&json!({
            "query": "tanstack",
            "errors": "data",
            "invalidate": "off",
            "staleTime": "contract",
            "infinite": "off",
            "useClientDirective": "off",
            "keys": { "root": "tasksApi" }
        }))?;

        assert_eq!(options.errors, FrontErrors::Data);
        assert_eq!(options.invalidate, InvalidateMode::Off);
        assert_eq!(options.stale_time, StaleTimeMode::Contract);
        assert_eq!(options.infinite, InfiniteMode::Off);
        assert_eq!(options.use_client_directive, UseClientDirective::Off);
        assert_eq!(options.keys_root(), Some("tasksApi"));
        assert_eq!(options.client_directive(), None);

        Ok(())
    }

    #[test]
    fn a_missing_or_unknown_query_is_refused_by_name() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(refusal_codes(&json!({}))?, ["options.query.missing"]);
        assert_eq!(
            refusal_codes(&json!({ "query": "apollo" }))?,
            ["options.query.invalid"]
        );
        assert_eq!(refusal_codes(&json!(null))?, ["options.invalid"]);

        Ok(())
    }

    #[test]
    fn absent_options_are_refused_as_a_missing_query() {
        let Err(TargetFailure::Refused(refused)) = parse_react_query_options(None) else {
            panic!("absent options were parsed or failed otherwise");
        };

        assert_eq!(refused.0.len(), 1);
        assert_eq!(refused.0[0].code, "options.query.missing");
        assert_eq!(refused.0[0].member.as_deref(), Some("/query"));
    }

    #[test]
    fn an_unknown_key_or_switch_value_is_refused_by_name_all_at_once()
    -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            refusal_codes(&json!({
                "query": "tanstack",
                "retry": "contract",
                "errors": "log",
                "useClientDirective": "maybe",
                "keys": { "prefix": "x", "root": 1 }
            }))?,
            [
                "options.unknown",
                "options.errors.invalid",
                "options.useClientDirective.invalid",
                "options.unknown",
                "options.keys.root.invalid"
            ]
        );
        assert_eq!(
            refusal_codes(&json!({ "query": "tanstack", "keys": "tasks" }))?,
            ["options.keys.invalid"]
        );

        Ok(())
    }

    #[test]
    fn unknown_keys_are_refused_in_javascript_key_order() -> Result<(), Box<dyn std::error::Error>>
    {
        let text = r#"{"query":"tanstack","b":1,"10":1,"2":1,"a":1}"#;
        let written: serde_json::Value = serde_json::from_str(text)?;
        let refusals = match parse_react_query_options(Some(&JsonValue::try_from(written)?)) {
            Err(TargetFailure::Refused(refused)) => refused.0,
            other => return Err(format!("expected refusals, got {other:?}").into()),
        };
        let members: Vec<Option<String>> =
            refusals.into_iter().map(|refusal| refusal.member).collect();

        assert_eq!(
            members,
            [
                Some("/2".to_owned()),
                Some("/10".to_owned()),
                Some("/b".to_owned()),
                Some("/a".to_owned())
            ]
        );

        Ok(())
    }

    #[test]
    fn stale_time_contract_is_refused_with_swr_and_rtk_and_keys_root_with_rtk()
    -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            refusal_codes(&json!({ "query": "swr", "staleTime": "contract" }))?,
            ["options.staleTime.unsupported"]
        );
        assert_eq!(
            refusal_codes(&json!({
                "query": "rtk",
                "staleTime": "contract",
                "keys": { "root": "tasks" }
            }))?,
            [
                "options.staleTime.unsupported",
                "options.keys.root.unsupported"
            ]
        );

        Ok(())
    }

    #[test]
    fn query_fetch_refuses_the_cache_options_and_parses_without_refresh_or_infinite_queries()
    -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            refusal_codes(&json!({
                "query": "fetch",
                "staleTime": "off",
                "invalidate": "resource",
                "infinite": "on",
                "keys": { "root": "tasks" }
            }))?,
            [
                "options.staleTime.unsupported",
                "options.invalidate.unsupported",
                "options.infinite.unsupported",
                "options.keys.root.unsupported"
            ]
        );

        let options = parsed(&json!({ "query": "fetch", "errors": "data" }))?;

        assert_eq!(options.query, QueryLibrary::Fetch);
        assert_eq!(options.errors, FrontErrors::Data);
        assert_eq!(options.invalidate, InvalidateMode::Off);
        assert_eq!(options.stale_time, StaleTimeMode::Off);
        assert_eq!(options.infinite, InfiniteMode::Off);

        Ok(())
    }
}
