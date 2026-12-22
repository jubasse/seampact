//! The reader of a client case: what it reads, and each thing it refuses by its JSON pointer.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a helper fails the test as the test would"
)]

use seampact_json::JsonValue;
use seampact_test_client::{ClientCase, Exchange, Need, OutcomeKind, ResponseContent};
use seampact_test_harness::{BareShape, HarnessError};

const VALID_CASE: &str = r#"{
  "id": "item-read", "title": "A task is read", "checks": ["CHK-047"], "profiles": ["default"],
  "steps": [
    { "call": { "api": "tasks", "operation": "getTask", "timeoutMs": 500,
        "clientHeaders": { "authorization": "Bearer {{userToken}}" },
        "input": { "path": { "taskId": "t1" } } },
      "request": { "method": "GET", "path": "/v1/tasks/t1", "query": { "state": ["open"], "limit": "1" },
        "headers": { "content-type": { "absent": true } } },
      "response": { "status": 200, "shape": "item", "body": { "taskId": "t1" } },
      "outcome": { "kind": "ok", "status": 200, "body": { "taskId": "t1" } } }
  ]
}"#;

fn json(text: &str) -> JsonValue {
    serde_json::from_str(text).unwrap()
}

fn member_at<'value>(value: &'value mut JsonValue, segment: &str) -> &'value mut JsonValue {
    match value {
        JsonValue::Object(object) => object.get_mut(segment).unwrap(),
        JsonValue::Array(items) => &mut items[segment.parse::<usize>().unwrap()],
        _ => panic!("no member {segment} in a scalar"),
    }
}

/// The valid case with the member at `pointer` added or replaced.
fn case_with(pointer: &str, replacement: &str) -> JsonValue {
    let mut case = json(VALID_CASE);
    let (parent_pointer, name) = pointer.rsplit_once('/').unwrap();
    let parent = parent_pointer.split('/').skip(1).fold(&mut case, member_at);
    let JsonValue::Object(parent) = parent else {
        panic!("{parent_pointer} is no object");
    };

    parent.insert(name.to_owned(), json(replacement));

    case
}

fn case_without(pointer: &str) -> JsonValue {
    let mut case = json(VALID_CASE);
    let (parent_pointer, name) = pointer.rsplit_once('/').unwrap();
    let parent = parent_pointer.split('/').skip(1).fold(&mut case, member_at);
    let JsonValue::Object(parent) = parent else {
        panic!("{parent_pointer} is no object");
    };

    parent.remove(name).unwrap();

    case
}

#[track_caller]
fn assert_refused(case: &JsonValue, pointer: &str, reason: &str) {
    let Err(HarnessError::Case { fault, .. }) = ClientCase::read(case, "item-read.json") else {
        panic!("the case is read, or refused without a pointer: {case:?}");
    };

    assert_eq!(fault.pointer, pointer, "reason: {}", fault.reason);
    assert!(
        fault.reason.contains(reason),
        "'{}' does not say '{reason}'",
        fault.reason
    );
}

#[test]
fn a_case_reads_into_its_call_exchange_and_outcome() {
    let case = ClientCase::read(&json(VALID_CASE), "item-read.json").unwrap();

    let step = &case.steps[0];

    assert_eq!(step.call.operation, "getTask");
    assert_eq!(step.call.timeout_ms, Some(500));
    assert_eq!(step.outcome.kind, OutcomeKind::Ok);

    let Exchange::Answered { request, response } = &step.exchange else {
        panic!("the step expects a request");
    };

    assert_eq!(
        request.query[0],
        ("state".to_owned(), vec!["open".to_owned()])
    );
    assert_eq!(request.query[1], ("limit".to_owned(), vec!["1".to_owned()]));
    assert!(matches!(
        response.content,
        ResponseContent::Shaped {
            shape: BareShape::Item,
            ..
        }
    ));
}

#[test]
fn needs_of_the_closed_list_are_read() {
    let case = case_with("/needs", r#"["signed-request", "cookie-csrf"]"#);

    let needs = ClientCase::read(&case, "item-read.json").unwrap().needs;

    assert_eq!(needs, [Need::SignedRequest, Need::CookieCsrf]);
}

#[test]
fn an_unknown_case_member_is_refused() {
    let case = case_with("/boot", "{}");

    assert_refused(&case, "/boot", "unknown member; use one of id, title");
}

#[test]
fn an_unknown_need_is_refused() {
    let case = case_with("/needs", r#"["websockets"]"#);

    assert_refused(
        &case,
        "/needs/0",
        "unknown need 'websockets'; use one of jsonapi-include",
    );
}

#[test]
fn an_empty_needs_list_is_refused() {
    let case = case_with("/needs", "[]");

    assert_refused(&case, "/needs", "at least one need");
}

#[test]
fn a_case_without_a_step_is_refused() {
    let case = case_with("/steps", "[]");

    assert_refused(&case, "/steps", "at least one step");
}

#[test]
fn an_unknown_step_member_is_refused() {
    let case = case_with("/steps/0/capture", "{}");

    assert_refused(&case, "/steps/0/capture", "unknown member");
}

#[test]
fn an_unknown_call_member_is_refused() {
    let case = case_with("/steps/0/call/signal", "true");

    assert_refused(&case, "/steps/0/call/signal", "unknown member");
}

#[test]
fn an_api_outside_the_default_ones_must_be_listed() {
    let case = case_with("/steps/0/call/api", r#""tasksPaging""#);

    assert_refused(&case, "/steps/0/call/api", "name it in `apis`");

    let listed = case_with("/apis", r#"["tasksPaging"]"#);

    assert!(ClientCase::read(&listed, "item-read.json").is_ok());
}

#[test]
fn an_operation_that_is_no_name_is_refused() {
    let case = case_with("/steps/0/call/operation", r#""get-task""#);

    assert_refused(&case, "/steps/0/call/operation", "does not match");
}

#[test]
fn an_unknown_input_member_is_refused() {
    let case = case_with("/steps/0/call/input/params", "{}");

    assert_refused(&case, "/steps/0/call/input/params", "unknown member");
}

#[test]
fn a_header_name_with_a_capital_is_refused() {
    let case = case_with("/steps/0/call/clientHeaders", r#"{ "Authorization": "x" }"#);

    assert_refused(
        &case,
        "/steps/0/call/clientHeaders/Authorization",
        "lowercase",
    );
}

#[test]
fn a_timeout_that_is_no_positive_whole_number_is_refused() {
    for timeout in ["0", "1.5", r#""500""#] {
        let case = case_with("/steps/0/call/timeoutMs", timeout);

        assert_refused(&case, "/steps/0/call/timeoutMs", "whole number");
    }
}

#[test]
fn a_null_optional_member_is_refused() {
    let case = case_with("/steps/0/call/input", "null");

    assert_refused(&case, "/steps/0/call/input", "leave the member out");
}

#[test]
fn a_step_must_say_what_arrives() {
    let case = case_without("/steps/0/request");

    assert_refused(&case, "/steps/0/request", "what must arrive");
}

#[test]
fn a_response_to_no_request_is_refused() {
    let case = case_with("/steps/0/request", "null");

    assert_refused(&case, "/steps/0/response", "leave the response out");
}

#[test]
fn a_request_without_a_response_is_refused() {
    let case = case_without("/steps/0/response");

    assert_refused(&case, "/steps/0/response", "expected a JSON object");
}

#[test]
fn a_call_that_sends_nothing_can_only_fail() {
    let mut case = case_without("/steps/0/response");
    let step = member_at(member_at(&mut case, "steps"), "0");
    *member_at(step, "request") = JsonValue::Null;

    assert_refused(&case, "/steps/0/outcome/kind", "can only report `failed`");
}

#[test]
fn a_method_in_lower_case_is_refused() {
    let case = case_with("/steps/0/request/method", r#""get""#);

    assert_refused(&case, "/steps/0/request/method", "does not match");
}

#[test]
fn a_path_holding_a_query_is_refused() {
    let case = case_with("/steps/0/request/path", r#""/v1/tasks?limit=1""#);

    assert_refused(&case, "/steps/0/request/path", "does not match");
}

#[test]
fn a_query_name_without_a_text_is_refused() {
    let empty = case_with("/steps/0/request/query", r#"{ "state": [] }"#);
    let number = case_with("/steps/0/request/query", r#"{ "limit": 1 }"#);

    assert_refused(&empty, "/steps/0/request/query/state", "at least one text");
    assert_refused(&number, "/steps/0/request/query/limit", "a text or a list");
}

#[test]
fn a_header_check_holds_exactly_one_member() {
    for check in ["{}", r#"{ "equals": "a", "excludes": "b" }"#] {
        let case = case_with("/steps/0/request/headers/x-trace", check);

        assert_refused(&case, "/steps/0/request/headers/x-trace", "holds one of");
    }
}

#[test]
fn a_header_check_that_can_match_nothing_is_refused() {
    let absent = case_with("/steps/0/request/headers/x-trace", r#"{ "absent": false }"#);
    let contains = case_with("/steps/0/request/headers/x-trace", r#"{ "contains": [] }"#);
    let pattern = case_with("/steps/0/request/headers/x-trace", r#"{ "pattern": "(" }"#);

    assert_refused(&absent, "/steps/0/request/headers/x-trace/absent", "`true`");
    assert_refused(
        &contains,
        "/steps/0/request/headers/x-trace/contains",
        "at least one text",
    );
    assert_refused(
        &pattern,
        "/steps/0/request/headers/x-trace/pattern",
        "is no pattern",
    );
}

#[test]
fn an_unknown_shape_is_refused() {
    let case = case_with("/steps/0/response/shape", r#""record""#);

    assert_refused(&case, "/steps/0/response/shape", "unknown shape 'record'");
}

#[test]
fn raw_bytes_beside_a_shape_are_refused() {
    let case = case_with(
        "/steps/0/response/raw",
        r#"{ "contentType": "text/plain", "text": "x" }"#,
    );

    assert_refused(&case, "/steps/0/response/raw", "takes the place");
}

#[test]
fn a_body_that_does_not_fit_its_shape_is_refused() {
    for (shape, pointer, reason) in [
        ("empty", "/steps/0/response/body", "has no `body`"),
        ("list", "/steps/0/response/body", "expected a JSON array"),
        (
            "page",
            "/steps/0/response/body/items",
            "expected a JSON array",
        ),
        ("error", "/steps/0/response/body/code", "expected a string"),
    ] {
        let case = case_with("/steps/0/response/shape", &format!("\"{shape}\""));

        assert_refused(&case, pointer, reason);
    }
}

#[test]
fn an_unknown_outcome_kind_is_refused() {
    let case = case_with("/steps/0/outcome/kind", r#""unsupported""#);

    assert_refused(&case, "/steps/0/outcome/kind", "unknown kind 'unsupported'");
}

#[test]
fn a_member_an_outcome_kind_does_not_have_is_refused() {
    let case = case_with(
        "/steps/0/outcome",
        r#"{ "kind": "failed", "reason": "boom" }"#,
    );

    assert_refused(&case, "/steps/0/outcome/reason", "unknown member");
}

#[test]
fn a_replayed_flag_that_is_no_boolean_is_refused() {
    let case = case_with("/steps/0/outcome/replayed", r#""true""#);

    assert_refused(&case, "/steps/0/outcome/replayed", "`true` or `false`");
}
