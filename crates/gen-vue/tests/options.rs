//! The vue target's options: the defaults, the switches, the refusals by name in the order the
//! options are read, and the library with no cache.

use seampact_gen_vue::{QueryLibrary, VUE, VueQueryOptions};
use seampact_json::JsonValue;
use seampact_plan::target_options::{FrontErrors, InfiniteMode, InvalidateMode, StaleTimeMode};
use seampact_target::{Refusal, TargetDefinition};
use seampact_target_testing::{TestResult, refusals_of};
use serde_json::{Value, json};

fn parsed(raw: &Value) -> TestResult<VueQueryOptions> {
    let value = JsonValue::try_from(raw.clone())?;

    Ok(VUE
        .parse_options(Some(&value))
        .map_err(|failure| failure.to_string())?)
}

fn refusals_for(raw: &Value) -> TestResult<Vec<Refusal>> {
    let value = JsonValue::try_from(raw.clone())?;

    match VUE.parse_options(Some(&value)) {
        Ok(options) => Err(format!("the options were parsed: {options:?}").into()),
        Err(failure) => refusals_of(failure),
    }
}

#[test]
fn absent_options_are_refused_as_a_missing_query() -> TestResult {
    let Err(failure) = VUE.parse_options(None) else {
        return Err("absent options were parsed".into());
    };
    let refusals = refusals_of(failure)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "options.query.missing");
    assert_eq!(refusals[0].member.as_deref(), Some("/query"));

    Ok(())
}

fn codes_of(raw: &Value) -> TestResult<Vec<String>> {
    Ok(refusals_for(raw)?
        .into_iter()
        .map(|refusal| refusal.code)
        .collect())
}

#[test]
fn only_query_is_required_and_every_switch_has_its_default() -> TestResult {
    assert_eq!(
        parsed(&json!({ "query": "tanstack" }))?,
        VueQueryOptions {
            query: QueryLibrary::Tanstack,
            errors: FrontErrors::Throw,
            invalidate: InvalidateMode::Resource,
            stale_time: StaleTimeMode::Off,
            infinite: InfiniteMode::On,
            keys_root: None,
        }
    );

    Ok(())
}

#[test]
fn every_switch_and_keys_root_are_read_stale_time_contract_included() -> TestResult {
    assert_eq!(
        parsed(&json!({
            "query": "pinia-colada",
            "errors": "data",
            "invalidate": "off",
            "staleTime": "contract",
            "infinite": "off",
            "keys": { "root": "tasksApi" },
        }))?,
        VueQueryOptions {
            query: QueryLibrary::PiniaColada,
            errors: FrontErrors::Data,
            invalidate: InvalidateMode::Off,
            stale_time: StaleTimeMode::Contract,
            infinite: InfiniteMode::Off,
            keys_root: Some("tasksApi".to_owned()),
        }
    );

    Ok(())
}

#[test]
fn a_missing_or_unknown_query_an_unknown_key_and_reacts_directive_are_refused_by_name() -> TestResult
{
    assert_eq!(codes_of(&json!({}))?, ["options.query.missing"]);
    assert_eq!(
        codes_of(&json!({ "query": "swr" }))?,
        ["options.query.invalid"]
    );
    assert_eq!(codes_of(&Value::Null)?, ["options.invalid"]);
    assert_eq!(
        codes_of(&json!({
            "query": "tanstack",
            "useClientDirective": "off",
            "errors": "log",
            "keys": "tasks",
        }))?,
        [
            "options.unknown",
            "options.errors.invalid",
            "options.keys.invalid"
        ]
    );

    Ok(())
}

#[test]
fn query_fetch_refuses_the_cache_options_by_name_and_parses_without_refresh_or_infinite_queries()
-> TestResult {
    assert_eq!(
        codes_of(&json!({
            "query": "fetch",
            "staleTime": "off",
            "invalidate": "resource",
            "infinite": "on",
            "keys": { "root": "tasks" },
        }))?,
        [
            "options.staleTime.unsupported",
            "options.invalidate.unsupported",
            "options.infinite.unsupported",
            "options.keys.root.unsupported"
        ]
    );
    assert_eq!(
        parsed(&json!({ "query": "fetch", "errors": "data" }))?,
        VueQueryOptions {
            query: QueryLibrary::Fetch,
            errors: FrontErrors::Data,
            invalidate: InvalidateMode::Off,
            stale_time: StaleTimeMode::Off,
            infinite: InfiniteMode::Off,
            keys_root: None,
        }
    );

    Ok(())
}

#[test]
fn unknown_keys_are_refused_in_the_order_javascript_lists_them() -> TestResult {
    let raw = JsonValue::object([
        ("query", JsonValue::text("tanstack")),
        ("b", JsonValue::text("")),
        ("10", JsonValue::text("")),
        ("9", JsonValue::text("")),
        ("a", JsonValue::text("")),
    ]);
    let Err(failure) = VUE.parse_options(Some(&raw)) else {
        return Err("the options were parsed".into());
    };
    let refusals = refusals_of(failure)?;
    let members: Vec<&str> = refusals
        .iter()
        .filter_map(|refusal| refusal.member.as_deref())
        .collect();

    assert_eq!(members, ["/9", "/10", "/b", "/a"]);

    Ok(())
}
