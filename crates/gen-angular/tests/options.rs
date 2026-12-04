//! The angular target's options: plain fetch as the only library, the cache options it refuses,
//! and the opt-in `state`.

use seampact_gen_angular::{ANGULAR, AngularQueryOptions, StateLibrary};
use seampact_json::JsonValue;
use seampact_plan::target_options::{FrontErrors, InfiniteMode};
use seampact_target::{Refusal, TargetDefinition};
use seampact_target_testing::{TestResult, refusals_of};
use serde_json::{Value, json};

fn parsed(raw: &Value) -> TestResult<AngularQueryOptions> {
    let value = JsonValue::try_from(raw.clone())?;

    Ok(ANGULAR
        .parse_options(Some(&value))
        .map_err(|failure| failure.to_string())?)
}

fn refusals_for(raw: &Value) -> TestResult<Vec<Refusal>> {
    let value = JsonValue::try_from(raw.clone())?;

    match ANGULAR.parse_options(Some(&value)) {
        Ok(options) => Err(format!("the options were parsed: {options:?}").into()),
        Err(failure) => refusals_of(failure),
    }
}

#[test]
fn absent_options_are_refused_as_a_missing_query() -> TestResult {
    let Err(failure) = ANGULAR.parse_options(None) else {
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
fn query_fetch_parses_without_infinite_queries_and_errors_are_read() -> TestResult {
    assert_eq!(
        parsed(&json!({ "query": "fetch", "errors": "data" }))?,
        AngularQueryOptions {
            errors: FrontErrors::Data,
            infinite: InfiniteMode::Off,
            state: None,
        }
    );

    Ok(())
}

#[test]
fn a_missing_or_library_query_an_unknown_key_and_the_cache_options_are_refused_by_name()
-> TestResult {
    assert_eq!(codes_of(&json!({}))?, ["options.query.missing"]);
    assert_eq!(
        codes_of(&json!({ "query": "tanstack" }))?,
        ["options.query.invalid"]
    );
    assert_eq!(codes_of(&Value::Null)?, ["options.invalid"]);
    assert_eq!(
        codes_of(&json!({ "query": "fetch", "useClientDirective": "off" }))?,
        ["options.unknown"]
    );
    assert_eq!(
        codes_of(&json!({
            "query": "fetch",
            "staleTime": "off",
            "invalidate": "resource",
            "keys": { "root": "t" },
        }))?,
        [
            "options.staleTime.unsupported",
            "options.invalidate.unsupported",
            "options.keys.root.unsupported"
        ]
    );

    Ok(())
}

#[test]
fn state_ngrx_and_ngrx_signals_parse_another_value_is_refused_as_invalid() -> TestResult {
    assert_eq!(
        parsed(&json!({ "query": "fetch", "state": "ngrx" }))?.state,
        Some(StateLibrary::Ngrx)
    );
    assert_eq!(
        parsed(&json!({ "query": "fetch", "state": "ngrx-signals" }))?.state,
        Some(StateLibrary::NgrxSignals)
    );

    let refused = refusals_for(&json!({ "query": "fetch", "state": "redux" }))?;

    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].code, "options.state.invalid");
    assert_eq!(refused[0].member.as_deref(), Some("/state"));
    assert_eq!(
        refused[0].message,
        "The option 'state' is \"redux\", not one of ngrx, ngrx-signals."
    );
    assert_eq!(
        refused[0].fix,
        "Write 'state: ngrx' or 'state: ngrx-signals', or drop 'state'."
    );
    assert_eq!(
        codes_of(&json!({ "query": "fetch", "state": true }))?,
        ["options.state.invalid"]
    );

    Ok(())
}

#[test]
fn a_cache_options_fix_offers_no_library_when_plain_fetch_is_the_only_value() -> TestResult {
    let refused = refusals_for(&json!({ "query": "fetch", "infinite": "on" }))?;

    assert_eq!(refused[0].fix, "Drop 'infinite'.");

    Ok(())
}
