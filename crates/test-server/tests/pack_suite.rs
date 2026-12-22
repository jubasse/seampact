//! The `pack:<name>` suite over the golden IRs of the first-party packs.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a helper fails the test as the test would"
)]

#[path = "../../test-harness/tests/support/mod.rs"]
mod support;

use seampact_json::{JsonValue, stringify_json};
use seampact_test_harness::{HeaderCheck, SentRequest, SuiteProfile};
use seampact_test_server::{
    BodyExpectation, CaseBody, CaseStep, HttpCase, PackSuite, RequestStep, shipped_cases,
};
use support::{PackContracts, value};

fn suite_of<'ir>(contracts: &'ir PackContracts, pack: &str) -> PackSuite<'ir> {
    PackSuite::try_new(
        &contracts.api,
        &[&contracts.service],
        &format!("@seampact/pack-{pack}"),
        &shipped_cases().unwrap(),
    )
    .unwrap()
}

fn http_case<'suite>(suite: &'suite PackSuite<'_>, id: &str) -> &'suite HttpCase {
    let case = suite
        .cases
        .iter()
        .find(|case| case.header.id == id)
        .unwrap();

    match &case.body {
        CaseBody::Http(http_case) => http_case,
        CaseBody::Boot(_) => panic!("case '{id}' sends no request"),
    }
}

fn request_steps(case: &HttpCase) -> Vec<&RequestStep> {
    case.steps
        .iter()
        .filter_map(|step| match step {
            CaseStep::Request(step) => Some(step.as_ref()),
            CaseStep::Script(_) => None,
        })
        .collect()
}

fn expected_body(step: &RequestStep) -> String {
    match &step.expect.body {
        Some(BodyExpectation::Subset(body)) => stringify_json(body),
        other => panic!("the step expects no subset body: {other:?}"),
    }
}

#[test]
fn the_default_cases_of_a_pack_come_before_its_own() {
    let contracts = PackContracts::of("hal");
    let suite = suite_of(&contracts, "hal");
    let shipped = shipped_cases().unwrap();
    let ids_of = |profile: &SuiteProfile| -> Vec<&str> {
        shipped
            .iter()
            .filter(|case| case.header.profiles.contains(profile))
            .map(|case| case.header.id.as_str())
            .collect()
    };

    let ids: Vec<&str> = suite
        .cases
        .iter()
        .map(|case| case.header.id.as_str())
        .collect();

    assert_eq!(suite.profile, SuiteProfile::Pack("hal".to_owned()));
    assert_eq!(
        ids,
        [ids_of(&SuiteProfile::Default), ids_of(&suite.profile)].concat()
    );
    assert!(
        suite.refusals.contains_key("page-links-next-page"),
        "{:?}",
        suite.refusals
    );
}

#[test]
fn a_default_case_expects_the_media_types_of_the_pack() {
    let contracts = PackContracts::of("hal");
    let suite = suite_of(&contracts, "hal");

    let step = request_steps(http_case(&suite, "unknown-content-encoding-unsupported"))[0];
    let content_type = step
        .expect
        .headers
        .iter()
        .find(|(name, _)| name == "content-type")
        .unwrap();
    let HeaderCheck::Contains(parts) = &content_type.1 else {
        panic!("a contains check, got {:?}", content_type.1);
    };

    assert_eq!(parts, &[suite.reader.error_media().to_owned()]);
}

#[test]
fn a_pack_names_the_limit_parameter_and_the_issue_on_it() {
    let contracts = PackContracts::of("spring");
    let suite = suite_of(&contracts, "spring");

    let step = request_steps(http_case(&suite, "limit-above-max-refused"))[0];
    let query = step.request.query.as_ref().unwrap();

    assert_eq!(query.keys().collect::<Vec<_>>(), ["size"]);
    assert!(
        expected_body(step).contains(r#""pointer":"/size""#),
        "{}",
        expected_body(step)
    );
}

#[test]
fn a_rebound_schema_invalid_code_takes_its_status_and_issue_member() {
    let contracts = PackContracts::of("api-platform");
    let suite = suite_of(&contracts, "api-platform");

    let step = request_steps(http_case(&suite, "issues-reported-together"))[0];
    let body = expected_body(step);

    assert_eq!(step.expect.status, 422);
    assert!(body.contains(r#""code":"api.validation_failed""#), "{body}");
    assert!(
        body.contains(
            r#""violations":[{"propertyPath":"/taskId"},{"propertyPath":"/x-deadline"}]"#
        ),
        "{body}"
    );
    assert!(!body.contains(r#""issues""#), "{body}");
}

#[test]
fn a_scripted_page_answers_its_total_under_a_style_that_asks_for_it() {
    let contracts = PackContracts::of("hal");
    let suite = suite_of(&contracts, "hal");

    let case = http_case(&suite, "undeclared-member-stripped-from-page-items");
    let script = stringify_json(&case.script.to_json());

    assert!(script.contains(r#"],"total":1}"#), "{script}");
}

#[test]
fn a_path_outside_every_surface_prefix_is_read_as_sent() {
    let contracts = PackContracts::of("hal");
    let suite = suite_of(&contracts, "hal");
    let page_not_found: JsonValue = value(r#"{"message":"the app's own 404"}"#);
    let read = |path| {
        suite.reader.read(
            404,
            &page_not_found,
            SentRequest {
                method: "GET",
                path,
            },
        )
    };

    assert_eq!(read("/outside?page=1").json, page_not_found);
    assert_eq!(read("/outside?page=1").failures, Vec::<String>::new());
    assert_ne!(read("/v1/nothing").failures, Vec::<String>::new());
}
