//! The cases the binary holds: every file of `cases/`, each one readable and fillable.

#![allow(
    clippy::unwrap_used,
    reason = "a helper fails the test as the test would"
)]

use camino::Utf8Path;
use seampact_json::JsonValue;
use seampact_test_client::embedded_cases;
use seampact_test_harness::{Placeholders, read_case_files};

fn cases_directory() -> &'static Utf8Path {
    Utf8Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/cases"))
}

#[test]
fn every_case_file_is_embedded_and_read() {
    let files = read_case_files(cases_directory(), &["steps", "needs"]).unwrap();
    let file_ids: Vec<&str> = files.iter().map(|file| file.header.id.as_str()).collect();
    let cases = embedded_cases().unwrap();
    let embedded_ids: Vec<&str> = cases.iter().map(|case| case.header.id.as_str()).collect();

    assert_eq!(embedded_ids, file_ids);
}

#[test]
fn every_placeholder_of_a_case_has_a_value() {
    let files = read_case_files(cases_directory(), &["steps", "needs"]).unwrap();

    for file in files {
        let credentials =
            ["userToken", "serviceJwt"].map(|name| (name.to_owned(), JsonValue::text("token")));
        let mut placeholders = Placeholders::new(credentials);
        let filled = placeholders.fill(&file.value);

        assert!(filled.is_ok(), "case {}: {filled:?}", file.header.id);
    }
}
