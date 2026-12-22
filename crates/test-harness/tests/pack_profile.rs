//! The profile of a convention pack, over the default cases of the server suite.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a helper fails the test as the test would"
)]

mod support;

use camino::Utf8PathBuf;
use seampact_json::{JsonObject, JsonValue};
use seampact_test_harness::{
    BareResponse, BareShape, CaseHeader, CaseRequest, PackProfile, SentRequest, SuiteProfile,
    read_case_files,
};
use support::{PackContracts, value};

fn member<'json>(value: &'json JsonValue, name: &str) -> Option<&'json JsonValue> {
    match value {
        JsonValue::Object(members) => members.get(name),
        _ => None,
    }
}

/// The header and the requests of a shipped server case.
fn shipped_case(id: &str) -> (CaseHeader, Vec<(String, Option<JsonObject>)>) {
    let directory =
        Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages/tools/http-suite/cases");
    let body_members = ["script", "steps", "hookCalls", "boot"];
    let file = read_case_files(&directory, &body_members)
        .unwrap()
        .into_iter()
        .find(|file| file.header.id == id)
        .unwrap();
    let header = file.header;
    let steps = member(&file.value, "steps")
        .and_then(JsonValue::as_items)
        .unwrap();
    let requests = steps
        .iter()
        .filter_map(|step| member(step, "request"))
        .map(|request| {
            let Some(JsonValue::String(path)) = member(request, "path") else {
                panic!("a request has a path, got {request:?}");
            };
            let query = match member(request, "query") {
                Some(JsonValue::Object(query)) => Some(query.clone()),
                _ => None,
            };

            (path.clone(), query)
        })
        .collect();

    (header, requests)
}

fn case_requests(requests: &[(String, Option<JsonObject>)]) -> Vec<CaseRequest<'_>> {
    requests
        .iter()
        .map(|(path, query)| CaseRequest {
            path,
            query: query.as_ref(),
        })
        .collect()
}

fn hal(contracts: &PackContracts) -> PackProfile<'_> {
    PackProfile::try_new(&contracts.api, &[&contracts.service], "@seampact/pack-hal").unwrap()
}

#[test]
fn a_pack_refuses_the_default_cases_it_cannot_run_by_name() {
    let contracts = PackContracts::of("hal");
    let profile = hal(&contracts);
    let refusal = |id: &str| {
        let (header, requests) = shipped_case(id);

        profile.refusal_of(&header, &case_requests(&requests))
    };

    assert_eq!(*profile.profile(), SuiteProfile::Pack("hal".to_owned()));
    assert_eq!(
        refusal("device-token-authenticates-device").as_deref(),
        Some("the case reaches tasksDevices, which the pack's app does not serve")
    );
    assert_eq!(
        refusal("page-links-next-page").as_deref(),
        Some("the case follows the reference's cursor paging style")
    );
    assert_eq!(refusal("every-operation-succeeds"), None);
}

#[test]
fn the_limit_parameter_takes_the_name_of_the_pack() {
    let contracts = PackContracts::of("hal");
    let profile = hal(&contracts);
    let (_, requests) = shipped_case("limit-above-max-refused");

    let renamed = profile.rename_request(case_requests(&requests)[0]);
    let in_path = profile.rename_request(CaseRequest {
        path: "/v1/tasks?limit=2&page=1",
        query: None,
    });

    let query = renamed.query.unwrap();

    assert!(query.contains_key("size"), "{query:?}");
    assert!(!query.contains_key("limit"), "{query:?}");
    assert_eq!(in_path.path, "/v1/tasks?size=2&page=1");
}

#[test]
fn the_writer_and_reader_of_a_profile_agree() {
    for pack in ["hal", "api-platform", "laravel", "spring", "jsonapi"] {
        let contracts = PackContracts::of(pack);
        let profile = PackProfile::try_new(
            &contracts.api,
            &[&contracts.service],
            &format!("@seampact/pack-{pack}"),
        )
        .unwrap();
        let item = value(r#"{"taskId":"t1"}"#);
        let facts = value(r#"{"self":"/v1/t1","resource":"Task","collection":"tasks"}"#);
        let JsonValue::Object(facts) = facts else {
            panic!("facts are an object");
        };

        let written = profile
            .writer()
            .unwrap()
            .write(BareResponse {
                shape: BareShape::Item,
                value: &item,
                facts: &facts,
                id_property: Some("taskId"),
            })
            .unwrap();
        let read = profile.reader().unwrap().read(
            200,
            &written.body.unwrap(),
            SentRequest {
                method: "GET",
                path: "/v1/channels/c1/tasks/t1",
            },
        );

        assert_eq!(read.json, item, "item of {pack}: {:?}", read.failures);
    }
}

#[test]
fn a_pack_that_sets_no_format_and_no_paging_style_has_no_profile() {
    let contracts = PackContracts::of("hal");

    let refusal = PackProfile::try_new(&contracts.api, &[], "@seampact/pack-other")
        .unwrap_err()
        .to_string();

    assert_eq!(
        refusal,
        "pack '@seampact/pack-other' sets no format and no paging style in this IR, so it has no profile"
    );
}
