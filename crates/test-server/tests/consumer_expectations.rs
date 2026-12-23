//! The `--expectations` file: what it holds, and each way it is refused.

use std::{fs, io};

use camino::Utf8PathBuf;
use seampact_test_harness::SuiteProfile;
use seampact_test_server::{ConsumerExpectations, InputRulePointers, shipped_cases};

/// The file `name` of this test run's scratch directory, holding `text`.
fn expectations_file(name: &str, text: &str) -> io::Result<Utf8PathBuf> {
    let file = Utf8PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.json"));

    fs::write(&file, text)?;

    Ok(file)
}

/// The message refusing a file holding `text`; empty when it is read.
fn refusal_of(name: &str, text: &str) -> io::Result<String> {
    let file = expectations_file(name, text)?;

    Ok(ConsumerExpectations::read(&file)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default())
}

#[test]
fn a_file_gives_refusals_and_input_rule_pointers() {
    let file = expectations_file(
        "both",
        r#"{"refusals":{"input-rules":"not yet"},"inputRulePointers":{"crossMember":"/start","unnamed":"/note"}}"#,
    )
    .unwrap();

    let expectations = ConsumerExpectations::read(&file).unwrap();

    assert_eq!(
        expectations.refusals.get("input-rules").map(String::as_str),
        Some("not yet")
    );
    assert_eq!(
        expectations.input_rule_pointers,
        InputRulePointers {
            cross_member: "/start".to_owned(),
            unnamed: "/note".to_owned(),
        }
    );
}

#[test]
fn an_empty_object_refuses_nothing_and_points_at_the_body_root() {
    let file = expectations_file("empty", "{}").unwrap();

    assert_eq!(
        ConsumerExpectations::read(&file).unwrap(),
        ConsumerExpectations::default()
    );
}

#[test]
fn a_file_that_cannot_be_read_is_refused() {
    let file = Utf8PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("absent.json");
    let message = ConsumerExpectations::read(&file).unwrap_err().to_string();

    assert!(message.starts_with("cannot read "), "{message}");
}

#[test]
fn a_file_that_is_not_json_is_refused() {
    let message = refusal_of("not-json", "{").unwrap();

    assert!(message.contains("is not JSON"), "{message}");
}

#[test]
fn a_document_that_is_no_object_is_refused() {
    let message = refusal_of("list", "[]").unwrap();

    assert!(message.contains("expected a JSON object"), "{message}");
}

#[test]
fn an_unknown_member_is_refused() {
    let message = refusal_of("unknown", r#"{"refusal":{}}"#).unwrap();

    assert!(message.contains("'/refusal'"), "{message}");
}

#[test]
fn a_reason_that_is_no_string_is_refused() {
    let message = refusal_of("reason", r#"{"refusals":{"input-rules":1}}"#).unwrap();

    assert!(message.contains("'/refusals/input-rules'"), "{message}");
}

#[test]
fn an_unknown_pointer_member_is_refused() {
    let message = refusal_of(
        "pointer-member",
        r#"{"inputRulePointers":{"crossMember":"","unnamed":"","other":""}}"#,
    )
    .unwrap();

    assert!(message.contains("'/inputRulePointers/other'"), "{message}");
}

#[test]
fn a_missing_pointer_is_refused() {
    let message = refusal_of(
        "pointer-missing",
        r#"{"inputRulePointers":{"crossMember":""}}"#,
    )
    .unwrap();

    assert!(
        message.contains("'/inputRulePointers/unnamed'"),
        "{message}"
    );
}

#[test]
fn a_refusal_naming_no_case_of_the_run_or_of_a_target_profile_is_refused() {
    let cases = shipped_cases().unwrap();
    let mut expectations = ConsumerExpectations::default();
    let pack_case = cases
        .iter()
        .find(|case| {
            !case.header.runs_in_profile(&SuiteProfile::Default)
                && case
                    .header
                    .runs_in_profile(&SuiteProfile::Pack("hal".to_owned()))
        })
        .unwrap();
    let boot_case = cases
        .iter()
        .find(|case| case.header.runs_in_profile(&SuiteProfile::Boot))
        .unwrap();

    // A boot refusal stays in the file a `default` line reads.
    expectations
        .refusals
        .insert(boot_case.header.id.clone(), "why".to_owned());
    expectations
        .check_refusals(&cases, &[SuiteProfile::Default])
        .unwrap();

    expectations
        .refusals
        .insert(pack_case.header.id.clone(), "why".to_owned());
    expectations
        .check_refusals(&cases, &[SuiteProfile::Pack("hal".to_owned())])
        .unwrap();

    let message = expectations
        .check_refusals(&cases, &[SuiteProfile::Default])
        .unwrap_err()
        .to_string();

    assert!(message.ends_with(&pack_case.header.id), "{message}");
}
