//! What a received response, the logged lines and a request signature give.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a helper fails the test as the test would"
)]

use seampact_json::JsonValue;
use seampact_test_server::{
    CaseBody, CaseStep, ReceivedResponse, RequestStep, ResponseHeaders, STRIPE_V1_SCHEME,
    ServerCase, check_log_lines, check_response,
};
use serde_json::{Value, json};

fn steps_of(steps: &Value) -> Vec<RequestStep> {
    let case = json!({
        "id": "checked",
        "title": "Checked",
        "checks": ["CHK-012"],
        "profiles": ["default"],
        "steps": steps,
    });
    let parsed: JsonValue = serde_json::from_str(&case.to_string()).unwrap();
    let CaseBody::Http(http) = ServerCase::read(&parsed, "case.json").unwrap().body else {
        panic!("not an http case")
    };

    http.steps
        .into_iter()
        .map(|step| match step {
            CaseStep::Request(step) => *step,
            CaseStep::Script(_) => panic!("not a request step"),
        })
        .collect()
}

fn step_expecting(expect: &Value) -> RequestStep {
    let steps =
        steps_of(&json!([{ "request": { "method": "GET", "path": "/" }, "expect": expect }]));

    steps.into_iter().next().unwrap()
}

fn signed_step(scheme: &str, age_seconds: u64) -> Value {
    json!({
        "request": {
            "method": "POST",
            "path": "/",
            "sign": { "scheme": scheme, "header": "stripe-signature", "secret": "s", "ageSeconds": age_seconds },
        },
        "expect": { "status": 200 },
    })
}

fn response(status: u16, headers: &[(&str, &str)], text: &str) -> ReceivedResponse {
    let headers: ResponseHeaders = headers.iter().copied().collect();

    ReceivedResponse::new(status, headers, text.to_owned())
}

#[test]
fn a_matching_response_has_no_failure() {
    let step = step_expecting(&json!({
        "status": 200,
        "headers": {
            "link": { "contains": ["rel=\"next\"", "rel=\"first\""] },
            "etag": { "equals": "\"1\"" },
            "vary": { "excludes": "origin" },
            "allow": { "absent": true },
        },
        "body": { "items": [{ "n": 1 }] },
        "absent": ["/nextCursor", "/items/1"],
    }));
    let received = response(
        200,
        &[
            ("Link", "<a>; rel=\"next\""),
            ("link", "<b>; rel=\"first\""),
            ("etag", "\"1\""),
        ],
        r#"{"items":[{"n":1.0,"extra":true}]}"#,
    );

    assert_eq!(
        check_response(&step.expect, &received),
        Vec::<String>::new()
    );
}

#[test]
fn every_mismatch_is_a_sentence_in_the_order_checked() {
    let step = step_expecting(&json!({
        "status": 201,
        "headers": {
            "etag": { "equals": "a" },
            "link": { "contains": ["next"] },
            "vary": { "excludes": "origin" },
            "allow": { "absent": true },
            "location": { "equals": "x" },
        },
        "body": { "list": [1, 2], "name": "n", "missing": null, "nested": { "a": 1 } },
        "absent": ["/name"],
    }));
    let received = response(
        200,
        &[("etag", "b"), ("vary", "origin"), ("allow", "GET")],
        r#"{"list":[1],"name":"m","nested":2}"#,
    );

    assert_eq!(
        check_response(&step.expect, &received),
        [
            r#"status 200, expected 201; body: {"list":[1],"name":"m","nested":2}"#,
            "header 'etag' is 'b', expected 'a'",
            "header 'link' is absent",
            "header 'vary' is 'origin', expected without 'origin'",
            "header 'allow' is 'GET', expected absent",
            "header 'location' is absent",
            "body at '/list' is [1], expected [1,2]",
            r#"body at '/name' is "m", expected "n""#,
            "body member '/missing' is absent, expected null",
            r#"body at '/nested' is 2, expected {"a":1}"#,
            r#"body member '/name' is "m", expected absent"#,
        ]
    );
}

#[test]
fn a_body_text_is_exact_and_a_json_check_needs_json() {
    let text = step_expecting(&json!({ "status": 200, "bodyText": "ok" }));
    let subset = step_expecting(&json!({ "status": 200, "body": {}, "absent": ["/a"] }));

    assert_eq!(
        check_response(&text.expect, &response(200, &[], "ok\n")),
        [r#"body text "ok\n", expected "ok""#]
    );
    assert_eq!(
        check_response(&subset.expect, &response(200, &[], "<p>")),
        [r#"body is not JSON: "<p>""#, r#"body is not JSON: "<p>""#]
    );
}

#[test]
fn a_log_text_no_line_holds_and_one_a_line_leaks_are_reported() {
    let step = step_expecting(&json!({
        "status": 200,
        "logLines": { "contains": ["started", "denied"], "excludes": ["secret", "token"] },
    }));
    let lines = ["request started".to_owned(), "token secret".to_owned()];

    assert_eq!(
        check_log_lines(&step.expect.log_lines.unwrap(), &lines),
        [
            r#"no log line holds "denied"; lines: ["request started","token secret"]"#,
            r#"a log line holds "secret": ["token secret"]"#,
            r#"a log line holds "token": ["token secret"]"#,
        ]
    );
}

#[test]
fn a_request_signature_covers_the_timestamp_and_the_body() {
    let values: Vec<String> = steps_of(&json!([
        signed_step(STRIPE_V1_SCHEME, 0),
        signed_step(STRIPE_V1_SCHEME, 600),
        signed_step("stripe-v2", 0),
    ]))
    .iter()
    .map(|step| {
        step.request
            .sign
            .as_ref()
            .unwrap()
            .header_value("whsec_test", r#"{"id":"evt_1"}"#, 1_700_000_000)
            .unwrap_or_else(|error| error.to_string())
    })
    .collect();

    // The codes node's `createHmac("sha256", "whsec_test").update(`${t}.${body}`)` gives.
    assert_eq!(
        values,
        [
            "t=1700000000,v1=c89214b5b5da833daed6f0b8c5bb6bd58cea9022bd80ccc78230f3942d632925",
            "t=1699999400,v1=d877103760e37e317aa784a4690d648c75956bdf9b9916db4ce7e7f60a937052",
            "unknown signature scheme 'stripe-v2'; the runner signs with 'stripe-v1'",
        ]
    );
}
