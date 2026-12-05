//! The front options parser: the defaults, the switches, `keys.root`, the library with no cache,
//! the pairs a target refuses, and the refusals in the order the options are read.

use seampact_family_front_queries::refusal_code;
use seampact_family_front_queries::{
    FrontFramework, FrontQueryOptions, FrontQueryOptionsSpec, OptionSwitch, SwitchSettings,
    parse_front_query_options, switch_value,
};
use seampact_json::JsonValue;
use seampact_plan::target_options::{FrontErrors, InfiniteMode, InvalidateMode, StaleTimeMode};
use seampact_target::{Refusal, Refused};
use seampact_target_testing::TestResult;
use serde_json::{Value, json};

const TANSTACK: &str = "tanstack";
const FETCH: &str = "fetch";
const OWN_KEY: &str = "useClientDirective";

static FRAMEWORK: FrontFramework = FrontFramework {
    id: "react",
    queries_module: "queries",
    units_module: "hooks",
    unit_noun: "hook",
    units_suffix: "Hooks",
    client_directive: Some("\"use client\";"),
    libraries: &[TANSTACK, "swr", FETCH],
    no_cache_library: FETCH,
};

static FETCH_ONLY: FrontFramework = FrontFramework {
    libraries: &[FETCH],
    ..FRAMEWORK
};

const OWN_OPTION: OptionSwitch = OptionSwitch {
    key: OWN_KEY,
    invalid_code: "options.useClientDirective.invalid",
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum DirectiveSwitch {
    #[default]
    On,
    Off,
}

impl seampact_family_front_queries::SwitchValue for DirectiveSwitch {
    const ALL: &'static [Self] = &[Self::On, Self::Off];

    fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

fn read_own(raw: &seampact_json::JsonObject, refusals: &mut Vec<Refusal>) -> DirectiveSwitch {
    switch_value(raw, &OWN_OPTION, refusals)
}

fn refuse_swr_stale_time(
    query: &str,
    switches: SwitchSettings,
    _keys_root: Option<&str>,
) -> Vec<Refusal> {
    if query == "swr" && switches.stale_time == StaleTimeMode::Contract {
        return vec![Refusal::new(
            "options.staleTime.unsupported",
            "swr has no per-query place",
            "Drop it.",
        )];
    }

    Vec::new()
}

const SPEC: FrontQueryOptionsSpec<DirectiveSwitch> = FrontQueryOptionsSpec {
    own_keys: &[OWN_KEY],
    read_own_options: read_own,
    refuse_unsupported_pairs: refuse_swr_stale_time,
};

fn parsed(
    raw: &Value,
    framework: &FrontFramework,
) -> TestResult<Result<FrontQueryOptions<DirectiveSwitch>, Refused>> {
    let value = JsonValue::try_from(raw.clone())?;

    Ok(parse_front_query_options(Some(&value), framework, &SPEC))
}

fn refusals_of(raw: &Value, framework: &FrontFramework) -> TestResult<Vec<Refusal>> {
    match parsed(raw, framework)? {
        Err(Refused(refusals)) => Ok(refusals),
        Ok(options) => Err(format!("expected refusals, parsed {options:?}").into()),
    }
}

fn codes(refusals: &[Refusal]) -> Vec<&str> {
    refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect()
}

fn members(refusals: &[Refusal]) -> Vec<&str> {
    refusals
        .iter()
        .map(|refusal| refusal.member.as_deref().unwrap_or("<none>"))
        .collect()
}

#[test]
fn a_library_alone_reads_every_switch_as_its_default() -> TestResult {
    let options =
        parsed(&json!({ "query": "tanstack" }), &FRAMEWORK)?.map_err(|r| format!("{r}"))?;

    assert_eq!(options.query, TANSTACK);
    assert_eq!(options.switches.errors, FrontErrors::Throw);
    assert_eq!(options.switches.invalidate, InvalidateMode::Resource);
    assert_eq!(options.switches.stale_time, StaleTimeMode::Off);
    assert_eq!(options.switches.infinite, InfiniteMode::On);
    assert_eq!(options.own, DirectiveSwitch::On);
    assert_eq!(options.keys_root, None);

    Ok(())
}

#[test]
fn every_switch_and_the_keys_root_are_read() -> TestResult {
    let options = parsed(
        &json!({
            "query": "tanstack",
            "errors": "data",
            "invalidate": "off",
            "staleTime": "contract",
            "infinite": "off",
            "useClientDirective": "off",
            "keys": { "root": "tasks-api" }
        }),
        &FRAMEWORK,
    )?
    .map_err(|r| format!("{r}"))?;

    assert_eq!(options.switches.errors, FrontErrors::Data);
    assert_eq!(options.switches.invalidate, InvalidateMode::Off);
    assert_eq!(options.switches.stale_time, StaleTimeMode::Contract);
    assert_eq!(options.switches.infinite, InfiniteMode::Off);
    assert_eq!(options.own, DirectiveSwitch::Off);
    assert_eq!(options.keys_root.as_deref(), Some("tasks-api"));

    Ok(())
}

#[test]
fn options_that_are_not_an_object_are_refused_with_the_libraries() -> TestResult {
    for raw in [json!([]), json!(null), json!("tanstack"), json!(1)] {
        let refusals = refusals_of(&raw, &FRAMEWORK)?;

        assert_eq!(codes(&refusals), ["options.invalid"], "{raw}");
        assert_eq!(members(&refusals), [""]);
        assert_eq!(
            refusals[0].fix,
            "Write the target's `options` as an object with a `query` library: tanstack, swr, fetch."
        );
    }

    Ok(())
}

#[test]
fn absent_options_are_refused_as_a_missing_query() {
    let Err(Refused(refusals)) = parse_front_query_options(None, &FRAMEWORK, &SPEC) else {
        panic!("absent options were parsed");
    };

    assert_eq!(codes(&refusals), [refusal_code::OPTIONS_QUERY_MISSING]);
    assert_eq!(members(&refusals), ["/query"]);
}

#[test]
fn a_missing_query_is_refused_at_its_member() -> TestResult {
    let refusals = refusals_of(&json!({}), &FRAMEWORK)?;

    assert_eq!(codes(&refusals), [refusal_code::OPTIONS_QUERY_MISSING]);
    assert_eq!(members(&refusals), ["/query"]);
    assert_eq!(
        refusals[0].fix,
        "Set 'query' to one of tanstack, swr, fetch."
    );

    Ok(())
}

#[test]
fn a_query_that_is_no_library_is_refused_with_the_value_as_json() -> TestResult {
    for (raw, written) in [
        (json!("react-query"), "\"react-query\""),
        (json!(1e21), "1e+21"),
        (json!(null), "null"),
        (json!(["tanstack"]), "[\"tanstack\"]"),
    ] {
        let refusals = refusals_of(&json!({ "query": raw }), &FRAMEWORK)?;

        assert_eq!(codes(&refusals), [refusal_code::OPTIONS_QUERY_INVALID]);
        assert_eq!(
            refusals[0].message,
            format!("The option 'query' is {written}, not one of tanstack, swr, fetch.")
        );
    }

    Ok(())
}

#[test]
fn unknown_keys_come_first_in_javascript_key_order_with_escaped_members() -> TestResult {
    let refusals = refusals_of(
        &json!({ "b": 1, "10": 2, "a/b": 3, "9": 4, "query": "tanstack" }),
        &FRAMEWORK,
    )?;

    assert_eq!(codes(&refusals), ["options.unknown"; 4]);
    assert_eq!(members(&refusals), ["/9", "/10", "/b", "/a~1b"]);
    assert_eq!(
        refusals[0].message,
        "The option '9' is not one this target knows; it takes query, errors, invalidate, staleTime, infinite, useClientDirective, keys."
    );
    assert_eq!(refusals[0].fix, "Remove '9' from the target's `options`.");

    Ok(())
}

#[test]
fn a_switch_outside_its_values_is_refused_and_every_one_is_reported() -> TestResult {
    let refusals = refusals_of(
        &json!({
            "query": "tanstack",
            "infinite": true,
            "errors": "result",
            "staleTime": "always",
            "invalidate": 0,
            "useClientDirective": "maybe"
        }),
        &FRAMEWORK,
    )?;

    assert_eq!(
        codes(&refusals),
        [
            refusal_code::OPTIONS_ERRORS_INVALID,
            refusal_code::OPTIONS_INVALIDATE_INVALID,
            refusal_code::OPTIONS_STALE_TIME_INVALID,
            refusal_code::OPTIONS_INFINITE_INVALID,
            "options.useClientDirective.invalid",
        ]
    );
    assert_eq!(
        refusals[0].message,
        "The option 'errors' is \"result\", not one of throw, data."
    );
    assert_eq!(refusals[3].fix, "Set 'infinite' to one of on, off.");
    assert_eq!(members(&refusals)[4], "/useClientDirective");

    Ok(())
}

#[test]
fn keys_that_is_not_an_object_is_refused() -> TestResult {
    for keys in [json!(null), json!("root"), json!(["root"]), json!(1)] {
        let refusals = refusals_of(&json!({ "query": "tanstack", "keys": keys }), &FRAMEWORK)?;

        assert_eq!(
            codes(&refusals),
            [refusal_code::OPTIONS_KEYS_INVALID],
            "{keys}"
        );
        assert_eq!(members(&refusals), ["/keys"]);
    }

    Ok(())
}

#[test]
fn a_key_below_keys_other_than_root_is_unknown_and_root_still_reads() -> TestResult {
    let refusals = refusals_of(
        &json!({ "query": "tanstack", "keys": { "b": 1, "1": 2, "root": "x" } }),
        &FRAMEWORK,
    )?;

    assert_eq!(codes(&refusals), ["options.unknown", "options.unknown"]);
    assert_eq!(members(&refusals), ["/keys/1", "/keys/b"]);
    assert_eq!(
        refusals[0].message,
        "The option 'keys.1' is not one this target knows; 'keys' takes 'root' only."
    );
    assert_eq!(refusals[1].fix, "Remove 'b' from 'keys'.");

    Ok(())
}

#[test]
fn a_keys_root_that_is_not_a_non_empty_string_is_refused() -> TestResult {
    for (root, written) in [
        (json!(""), "\"\""),
        (json!(7), "7"),
        (json!(null), "null"),
        (json!({}), "{}"),
    ] {
        let refusals = refusals_of(
            &json!({ "query": "tanstack", "keys": { "root": root } }),
            &FRAMEWORK,
        )?;

        assert_eq!(codes(&refusals), [refusal_code::OPTIONS_KEYS_ROOT_INVALID]);
        assert_eq!(
            refusals[0].message,
            format!("The option 'keys.root' is {written}, not a non-empty string.")
        );
        assert_eq!(members(&refusals), ["/keys/root"]);
    }

    Ok(())
}

#[test]
fn keys_with_no_root_leaves_the_api_id() -> TestResult {
    let options = parsed(&json!({ "query": "tanstack", "keys": {} }), &FRAMEWORK)?
        .map_err(|r| format!("{r}"))?;

    assert_eq!(options.keys_root, None);

    Ok(())
}

#[test]
fn the_library_with_no_cache_refuses_each_cache_switch_in_a_fixed_order() -> TestResult {
    let refusals = refusals_of(
        &json!({
            "query": "fetch",
            "infinite": "off",
            "invalidate": "off",
            "staleTime": "off",
            "keys": { "root": "x" }
        }),
        &FRAMEWORK,
    )?;

    assert_eq!(
        codes(&refusals),
        [
            refusal_code::OPTIONS_STALE_TIME_UNSUPPORTED,
            refusal_code::OPTIONS_INVALIDATE_UNSUPPORTED,
            refusal_code::OPTIONS_INFINITE_UNSUPPORTED,
            refusal_code::OPTIONS_KEYS_ROOT_UNSUPPORTED,
        ]
    );
    assert_eq!(
        refusals[0].message,
        "The option 'staleTime' needs a query library's cache, which 'query: fetch' has not."
    );
    assert_eq!(
        refusals[0].fix,
        "Drop 'staleTime', or choose a query library: tanstack, swr."
    );
    assert_eq!(members(&refusals)[3], "/keys/root");
    assert_eq!(refusals[3].fix, "Drop 'keys.root'.");

    Ok(())
}

#[test]
fn with_no_other_library_the_fix_only_drops_the_option() -> TestResult {
    let refusals = refusals_of(&json!({ "query": "fetch", "infinite": "on" }), &FETCH_ONLY)?;

    assert_eq!(refusals[0].fix, "Drop 'infinite'.");

    Ok(())
}

#[test]
fn the_library_with_no_cache_parses_with_invalidate_and_infinite_off() -> TestResult {
    let options = parsed(&json!({ "query": "fetch", "errors": "data" }), &FRAMEWORK)?
        .map_err(|r| format!("{r}"))?;

    assert_eq!(options.query, FETCH);
    assert_eq!(options.switches.invalidate, InvalidateMode::Off);
    assert_eq!(options.switches.infinite, InfiniteMode::Off);
    assert_eq!(options.switches.errors, FrontErrors::Data);

    Ok(())
}

#[test]
fn a_pair_the_target_refuses_is_refused_after_the_options_it_reads() -> TestResult {
    let refusals = refusals_of(
        &json!({ "query": "swr", "staleTime": "contract", "errors": "nope" }),
        &FRAMEWORK,
    )?;

    assert_eq!(
        codes(&refusals),
        [
            refusal_code::OPTIONS_ERRORS_INVALID,
            "options.staleTime.unsupported"
        ]
    );

    Ok(())
}

#[test]
fn a_refused_switch_with_no_library_reports_the_library_first() -> TestResult {
    let refusals = refusals_of(&json!({ "errors": "nope" }), &FRAMEWORK)?;

    assert_eq!(
        codes(&refusals),
        [
            refusal_code::OPTIONS_QUERY_MISSING,
            refusal_code::OPTIONS_ERRORS_INVALID
        ]
    );

    Ok(())
}
