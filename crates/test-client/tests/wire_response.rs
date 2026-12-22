//! The embedded reference contract, and every case response written in it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a helper fails the test as the test would"
)]

use seampact_json::JsonValue;
use seampact_test_client::{
    ClientCase, ClientSuiteError, Exchange, ReferenceContract, WireResponse, embedded_cases,
};
use seampact_test_harness::SuiteProfile;
use serde_json::json;

fn reference() -> ReferenceContract {
    ReferenceContract::compile(&SuiteProfile::Default).unwrap()
}

fn written(case_id: &str, step: usize) -> WireResponse {
    let cases = embedded_cases().unwrap();
    let case = cases.iter().find(|case| case.header.id == case_id).unwrap();

    write_step(&reference(), case, step).unwrap()
}

fn write_step(
    reference: &ReferenceContract,
    case: &ClientCase,
    step: usize,
) -> Result<WireResponse, ClientSuiteError> {
    let step = &case.steps[step];
    let (contract, operation) = reference.operation(&step.call.api, &step.call.operation)?;

    match &step.exchange {
        Exchange::Answered { response, .. } => WireResponse::of(response, contract, operation),
        Exchange::NoRequest => panic!("the step answers no request"),
    }
}

fn header<'run>(response: &'run WireResponse, name: &str) -> Option<&'run str> {
    response
        .headers
        .iter()
        .find(|(header, _)| header.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn body_json(response: &WireResponse) -> serde_json::Value {
    serde_json::from_slice(&response.body).unwrap()
}

#[test]
fn every_case_calls_an_operation_of_the_reference_and_its_responses_are_written() {
    let reference = reference();

    for case in embedded_cases().unwrap() {
        for (index, step) in case.steps.iter().enumerate() {
            let place = format!("case {} step {index}", case.header.id);
            let found = reference.operation(&step.call.api, &step.call.operation);

            assert!(found.is_ok(), "{place}: {found:?}");

            if matches!(step.exchange, Exchange::Answered { .. }) {
                let response = write_step(&reference, &case, index);

                assert!(response.is_ok(), "{place}: {response:?}");
            }
        }
    }
}

#[test]
fn a_cursor_page_is_written_as_its_items_and_a_link_header() {
    let response = written("list-link-cursor", 0);

    assert_eq!(
        header(&response, "link"),
        Some("<?cursor=page%202>; rel=\"next\"")
    );
    assert_eq!(body_json(&response)[0]["title"], "First");
}

#[test]
fn a_changes_page_writes_its_facts_in_the_body() {
    let response = written("page-facts-in-body", 0);
    let body = body_json(&response);

    assert_eq!(body["next"], "change-2");
    assert_eq!(body["complete"], false);
    assert_eq!(body["limit"], 10);
}

#[test]
fn an_error_is_written_as_problem_details_and_case_headers_follow_the_format_ones() {
    let error = written("declared-error-params", 0);
    let replayed = written("replayed-write", 0);

    assert_eq!(
        header(&error, "content-type"),
        Some("application/problem+json")
    );
    assert_eq!(body_json(&error)["code"], "api.rate_limited");
    assert_eq!(body_json(&error)["retryAfterMs"], 1500);
    assert_eq!(header(&replayed, "idempotency-replayed"), Some("true"));
}

#[test]
fn an_empty_response_has_no_body_and_a_raw_one_is_sent_as_written() {
    let empty = written("no-content", 0);
    let raw = written("malformed-body", 1);

    assert_eq!((empty.status, empty.body.len()), (204, 0));
    assert_eq!(header(&empty, "content-type"), None);
    assert_eq!(header(&raw, "content-type"), Some("text/html"));
}

#[test]
fn a_response_the_format_cannot_carry_is_refused() {
    let reference = reference();
    let (contract, operation) = reference.operation("tasks", "listTasks").unwrap();
    let case: JsonValue = serde_json::from_value(json!({
        "id": "page-with-a-total",
        "title": "A cursor page has no total",
        "checks": [],
        "profiles": ["default"],
        "steps": [{
            "call": { "api": "tasks", "operation": "listTasks" },
            "request": { "method": "GET", "path": "/v1/tasks" },
            "response": { "status": 200, "shape": "page", "body": { "items": [], "total": 1 } },
            "outcome": { "kind": "ok", "status": 200 }
        }]
    }))
    .unwrap();
    let case = ClientCase::read(&case, "page-with-a-total").unwrap();

    let Exchange::Answered { response, .. } = &case.steps[0].exchange else {
        panic!("the step answers a request");
    };
    let refused = WireResponse::of(response, contract, operation).unwrap_err();

    assert!(
        refused.to_string().contains("the fact 'total'"),
        "{refused}"
    );
}

#[test]
fn a_pack_profile_is_refused_by_name() {
    let refused = ReferenceContract::compile(&SuiteProfile::Pack("hal".to_owned())).unwrap_err();

    assert!(refused.to_string().contains("'pack:hal'"), "{refused}");
}
