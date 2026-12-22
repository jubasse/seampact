//! The header maps and header expectations of a case, ported from `suite-case.ts`.
#![allow(clippy::unwrap_used, reason = "test helpers unwrap their own inputs")]

use seampact_json::JsonValue;
use seampact_test_harness::{HeaderCheck, header_checks_at, header_map_at};
use serde_json::{Value, json};

fn value_of(value: &Value) -> JsonValue {
    serde_json::from_value(value.clone()).unwrap()
}

fn check_of(expectation: &Value) -> HeaderCheck {
    let headers = value_of(&json!({ "x-trace": expectation }));

    header_checks_at(Some(&headers), "/headers")
        .unwrap()
        .remove(0)
        .1
}

#[test]
fn a_header_expectation_that_can_match_nothing_or_two_things_is_refused() {
    let refused = [
        (json!({}), "/headers/x-trace", "holds one of"),
        (
            json!({ "equals": "a", "excludes": "b" }),
            "/headers/x-trace",
            "holds one of",
        ),
        (
            json!({ "starts": "a" }),
            "/headers/x-trace/starts",
            "unknown member",
        ),
        (
            json!({ "absent": false }),
            "/headers/x-trace/absent",
            "`true`",
        ),
        (
            json!({ "contains": [] }),
            "/headers/x-trace/contains",
            "at least one",
        ),
        (
            json!({ "contains": [1] }),
            "/headers/x-trace/contains/0",
            "a string",
        ),
        (
            json!({ "pattern": "(" }),
            "/headers/x-trace/pattern",
            "is no pattern",
        ),
    ];

    for (expectation, pointer, reason) in refused {
        let headers = value_of(&json!({ "x-trace": expectation }));
        let error = header_checks_at(Some(&headers), "/headers").unwrap_err();

        assert_eq!(error.pointer, pointer, "input {expectation}");
        assert!(error.reason.contains(reason), "{error} for {expectation}");
    }
}

#[test]
fn a_header_name_with_a_capital_is_refused_in_both_maps() {
    let headers = value_of(&json!({ "X-Trace": "a" }));
    let from_map = header_map_at(Some(&headers), "/headers").unwrap_err();

    assert_eq!(
        from_map.to_string(),
        "header names are lowercase at '/headers/X-Trace'"
    );

    let checks = value_of(&json!({ "X-Trace": { "equals": "a" } }));
    let from_checks = header_checks_at(Some(&checks), "/headers").unwrap_err();

    assert_eq!(from_checks.pointer, "/headers/X-Trace");
}

#[test]
fn a_header_is_checked_present_or_absent() {
    let cases: [(Value, Option<&str>, &[&str]); 12] = [
        (json!({ "equals": "a" }), Some("a"), &[]),
        (
            json!({ "equals": "a" }),
            Some("b"),
            &["header 'x-trace' is 'b', expected 'a'"],
        ),
        (
            json!({ "equals": "a" }),
            None,
            &["header 'x-trace' is absent"],
        ),
        (
            json!({ "contains": ["a", "b"] }),
            Some("a"),
            &["header 'x-trace' is 'a', expected to contain 'b'"],
        ),
        (json!({ "excludes": "secret" }), None, &[]),
        (json!({ "excludes": "secret" }), Some("public"), &[]),
        (
            json!({ "excludes": "secret" }),
            Some("a secret"),
            &["header 'x-trace' is 'a secret', expected without 'secret'"],
        ),
        (json!({ "absent": true }), None, &[]),
        (
            json!({ "absent": true }),
            Some("a"),
            &["header 'x-trace' is 'a', expected absent"],
        ),
        (json!({ "pattern": "^[0-9]+$" }), Some("12"), &[]),
        (
            json!({ "pattern": "^[0-9]+$" }),
            Some("a"),
            &["header 'x-trace' is 'a', expected to match '^[0-9]+$'"],
        ),
        (
            json!({ "pattern": "^[0-9]+$" }),
            None,
            &["header 'x-trace' is absent"],
        ),
    ];

    for (expectation, value, expected) in cases {
        let failures = check_of(&expectation).failures("x-trace", value);

        assert_eq!(failures, expected, "input {expectation} on {value:?}");
    }
}
