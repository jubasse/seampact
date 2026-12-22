//! The case header reader, ported from the header tests of `suite-case.test.ts`.
#![allow(clippy::unwrap_used, reason = "test helpers unwrap their own inputs")]

use camino::Utf8PathBuf;
use seampact_json::JsonValue;
use seampact_test_harness::{CaseHeader, HarnessError, SuiteProfile, read_case_files};
use serde_json::{Value, json};

const SERVER_BODY_MEMBERS: [&str; 4] = ["script", "steps", "hookCalls", "boot"];

fn minimal_case(extra: &Value) -> JsonValue {
    let mut case = json!({
        "id": "some-case",
        "title": "Some case",
        "checks": ["CHK-001"],
        "profiles": ["default"],
    });

    for (name, value) in extra.as_object().unwrap() {
        case.as_object_mut()
            .unwrap()
            .insert(name.clone(), value.clone());
    }

    serde_json::from_value(case).unwrap()
}

fn header_of(extra: &Value) -> CaseHeader {
    let case = minimal_case(extra);

    CaseHeader::read(&case, "some-case.json", &SERVER_BODY_MEMBERS)
        .unwrap()
        .0
}

fn refusal_of(case: &JsonValue) -> String {
    CaseHeader::read(case, "some-case.json", &SERVER_BODY_MEMBERS)
        .unwrap_err()
        .to_string()
}

#[test]
fn refuses_a_header_member_of_another_form_at_its_pointer() {
    let refusals = [
        (
            json!({ "extra": 1 }),
            "at '/extra': unknown member; use one of id, title, checks, profiles, apis, targets, script, steps, hookCalls, boot",
        ),
        (
            json!({ "id": "Some Case" }),
            "at '/id': 'Some Case' does not match ^[a-z0-9]+(?:-[a-z0-9]+)*$",
        ),
        (json!({ "id": "some--case" }), "at '/id'"),
        (json!({ "title": 1 }), "at '/title': expected a string"),
        (
            json!({ "checks": "CHK-001" }),
            "at '/checks': expected a JSON array",
        ),
        (json!({ "checks": ["CHK-12"] }), "at '/checks/0'"),
        (
            json!({ "checks": [1] }),
            "at '/checks/0': expected a JSON object",
        ),
        (
            json!({ "checks": [{ "id": "CHK-001", "targets": [] }] }),
            "at '/checks/0/targets': a scoped check names at least one target",
        ),
        (
            json!({ "checks": [{ "id": "CHK-001", "only": [] }] }),
            "at '/checks/0/only': unknown member",
        ),
        (
            json!({ "checks": [{ "id": "CHK-1", "targets": ["nestjs"] }] }),
            "at '/checks/0/id'",
        ),
        (json!({ "profiles": ["fast"] }), "at '/profiles/0'"),
        (json!({ "profiles": ["pack:"] }), "at '/profiles/0'"),
        (
            json!({ "profiles": [] }),
            "at '/profiles': a case runs in at least one profile",
        ),
        (
            json!({ "targets": [] }),
            "at '/targets': a case names at least one target",
        ),
        (json!({ "targets": ["Nest"] }), "at '/targets/0'"),
        (
            json!({ "apis": [] }),
            "at '/apis': `apis` names at least one api",
        ),
        (json!({ "apis": ["tasks-devices"] }), "at '/apis/0'"),
    ];

    for (extra, expected) in refusals {
        let message = refusal_of(&minimal_case(&extra));

        assert!(
            message.contains(expected) && message.starts_with("some-case.json at "),
            "input {extra}: {message}"
        );
    }
}

#[test]
fn refuses_a_case_that_is_no_object_and_a_missing_member() {
    let not_an_object = JsonValue::Array(Vec::new());
    let without_a_title: JsonValue = serde_json::from_value(json!({ "id": "a" })).unwrap();

    assert_eq!(
        refusal_of(&not_an_object),
        "some-case.json at '': expected a JSON object"
    );
    assert_eq!(
        refusal_of(&without_a_title),
        "some-case.json at '/title': expected a string"
    );
}

#[test]
fn a_pack_profile_also_runs_the_default_cases() {
    let shared = header_of(&json!({}));
    let own = header_of(&json!({ "profiles": ["pack:hal"] }));
    let pack = SuiteProfile::Pack("hal".to_owned());

    assert!(shared.runs_in_profile(&pack));
    assert!(own.runs_in_profile(&pack));
    assert!(!own.runs_in_profile(&SuiteProfile::Default));
    assert!(!shared.runs_in_profile(&SuiteProfile::Boot));
    assert!(!shared.runs_in_profile(&SuiteProfile::Adapter("hal".to_owned())));
}

#[test]
fn a_case_applies_to_its_targets_and_their_variants() {
    let scoped = header_of(&json!({ "targets": ["nestjs", "express"] }));

    assert_eq!(scoped.outside_targets_reason("express4"), None);
    assert_eq!(
        scoped.outside_targets_reason("fastify"),
        Some("the case applies only to nestjs, express".to_owned())
    );
    assert_eq!(
        header_of(&json!({})).outside_targets_reason("fastify"),
        None
    );
}

#[test]
fn every_shipped_server_case_has_a_header() {
    let directory =
        Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages/tools/http-suite/cases");
    let file_count = directory.read_dir_utf8().unwrap().count();

    let cases = read_case_files(&directory, &SERVER_BODY_MEMBERS).unwrap();

    assert_ne!(file_count, 0, "no case file under {directory}");
    assert_eq!(cases.len(), file_count);
}

#[test]
fn a_cases_directory_holds_only_files_named_after_their_case() {
    let scratch = tempfile::tempdir().unwrap();
    let directory = Utf8PathBuf::from_path_buf(scratch.path().to_owned()).unwrap();
    let case = json!({ "id": "a", "title": "A", "checks": [], "profiles": ["default"] });

    std::fs::write(directory.join("b.json"), case.to_string()).unwrap();

    let misnamed = read_case_files(&directory, &[]).unwrap_err();

    std::fs::write(directory.join("notes.txt"), "").unwrap();

    let stray = read_case_files(&directory, &[]).unwrap_err();

    std::fs::remove_file(directory.join("notes.txt")).unwrap();
    std::fs::write(directory.join("b.json"), "{").unwrap();

    let broken = read_case_files(&directory, &[]).unwrap_err();

    assert!(
        matches!(misnamed, HarnessError::MisnamedCase { .. }),
        "{misnamed}"
    );
    assert!(matches!(stray, HarnessError::StrayFiles { .. }), "{stray}");
    assert!(matches!(broken, HarnessError::NotJson { .. }), "{broken}");
}
