//! The report of a suite run, as the checklist script reads it.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a helper fails the test as the test would"
)]

mod support;

use camino::Utf8PathBuf;
use seampact_json::{JsonValue, indented_json};
use seampact_test_harness::{CaseHeader, CaseOutcome, CaseResult, SuiteProfile, SuiteReport};
use support::value;

fn header(id: &str, checks: &str) -> CaseHeader {
    let case = value(&format!(
        r#"{{"id":"{id}","title":"{id}","checks":{checks},"profiles":["default"]}}"#
    ));

    CaseHeader::read(&case, id, &[]).unwrap().0
}

fn check_ids(report: &SuiteReport) -> Vec<String> {
    match report.to_json() {
        JsonValue::Object(members) => match members.get("checks") {
            Some(JsonValue::Object(checks)) => checks.keys().cloned().collect(),
            other => panic!("checks are an object, got {other:?}"),
        },
        other => panic!("a report is an object, got {other:?}"),
    }
}

fn boot_report(target: &str) -> SuiteReport {
    let passed = CaseResult::ran(&header("a", "[]"), target, Vec::new());

    SuiteReport::new(target.to_owned(), SuiteProfile::Boot, vec![passed])
}

#[test]
fn a_scoped_profile_check_is_written_only_for_its_targets() {
    assert_eq!(check_ids(&boot_report("symfony")), ["CHK-074", "CHK-084"]);
    assert_eq!(check_ids(&boot_report("laravel")), ["CHK-074", "CHK-083"]);
}

#[test]
fn a_target_variant_counts_as_its_target_for_a_scoped_profile_check() {
    assert_eq!(check_ids(&boot_report("express4")), ["CHK-074", "CHK-082"]);
}

#[test]
fn a_report_of_no_case_proves_nothing() {
    let report = SuiteReport::new("symfony".to_owned(), SuiteProfile::Boot, Vec::new());

    assert_eq!(check_ids(&report), [""; 0]);
}

#[test]
fn the_written_report_is_the_text_the_typescript_suite_writes() {
    let checks = r#"["CHK-010",{"id":"CHK-011","targets":["hono"]}]"#;
    let report = SuiteReport::new(
        "nestjs".to_owned(),
        SuiteProfile::Pack("hal".to_owned()),
        vec![
            CaseResult::ran(&header("passing", checks), "nestjs", Vec::new()),
            CaseResult::ran(
                &header("failing", checks),
                "nestjs",
                vec!["step 1: status 500".to_owned()],
            ),
            CaseResult::refused(
                &header("left-out", r#"["CHK-012"]"#),
                "nestjs",
                "no worker".to_owned(),
            ),
        ],
    );
    let directory = tempfile::tempdir().unwrap();
    let file = Utf8PathBuf::from_path_buf(directory.path().join("reports/run.json")).unwrap();

    report.write(&file).unwrap();

    let expected = value(
        r#"{"format":"seampact-http-suite-report/1","target":"nestjs","profile":"pack:hal",
            "summary":{"passed":1,"failed":1,"refused":1},
            "cases":[
                {"id":"passing","title":"passing","checks":["CHK-010"],"outcome":"passed",
                    "failures":[]},
                {"id":"failing","title":"failing","checks":["CHK-010"],"outcome":"failed",
                    "failures":["step 1: status 500"]},
                {"id":"left-out","title":"left-out","checks":["CHK-012"],"outcome":"refused",
                    "failures":[],"reason":"no worker"}],
            "checks":{
                "CHK-010":{"outcome":"failed","cases":["passing","failing"]},
                "CHK-012":{"outcome":"refused","cases":["left-out"]}}}"#,
    );

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        indented_json(&expected)
    );
    assert_eq!(report.count(CaseOutcome::Failed), 1);
}
