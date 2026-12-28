//! A whole comparison holds the halves and schema calls on disk to what the subject records.

#![cfg(test)]

mod support;

use seampact_json::JsonValue;
use seampact_oracle::{
    ApiRecord, Compilation, Fixture, HalfInput, HalfOutput, HalfRecord, OracleSubject,
    RecordedCall, RuleIdRegistry, Selection, SubjectAnswer, Verdict, run_oracle,
};
use support::scratch_repository;

/// The first integer a JavaScript number cannot hold, and the one it rounds to.
const BIG_INTEGER: &str = "9007199254740993";
const ROUNDED_BIG_INTEGER: &str = "9007199254740992";

const SCHEMAS_DELTA: &str = "halves/one/01-tree.schemas.json";
const SCHEMAS_DIAGNOSTICS: &str = "halves/one/01-tree.schemas.diagnostics.json";
const NODES_DELTA: &str = "halves/one/02-tree.nodes.json";
const SCHEMA_CALLS: &str = "schema-calls/one.json";

fn json(text: &str) -> JsonValue {
    serde_json::from_str(text).unwrap()
}

fn schema_calls_text(argument: &str) -> String {
    format!(
        "[\n  {{\n    \"method\": \"checkExample\",\n    \"args\": [\n      {argument}\n    ],\n    \"answer\": []\n  }}\n]\n"
    )
}

/// A subject that records these halves and one schema call, and runs any half to an empty delta.
struct Recording {
    halves: &'static [&'static str],
}

fn empty_output() -> HalfOutput {
    HalfOutput {
        delta: json("{}"),
        diagnostics: json("[]"),
    }
}

impl OracleSubject for Recording {
    fn compile(&self, _fixture: &Fixture) -> SubjectAnswer<Compilation> {
        SubjectAnswer::NotPorted
    }

    fn run_half(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _half: &str,
        _input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<HalfOutput> {
        SubjectAnswer::Ported(empty_output())
    }

    fn replay_schema_calls(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _input: &HalfInput<'_>,
        calls: &[RecordedCall],
    ) -> SubjectAnswer<Vec<Option<JsonValue>>> {
        SubjectAnswer::Ported(calls.iter().map(|call| call.answer.clone()).collect())
    }

    fn record_halves(&self, _fixture: &Fixture) -> SubjectAnswer<Vec<ApiRecord>> {
        let halves = self
            .halves
            .iter()
            .map(|half| HalfRecord {
                half: (*half).to_owned(),
                output: empty_output(),
            })
            .collect();

        SubjectAnswer::Ported(vec![ApiRecord {
            api: "one".to_owned(),
            halves,
            schema_calls: vec![RecordedCall {
                method: "checkExample".to_owned(),
                args: vec![json(BIG_INTEGER)],
                answer: Some(json("[]")),
            }],
        }])
    }

    fn rule_id_registry(&self) -> RuleIdRegistry {
        RuleIdRegistry::empty()
    }
}

fn compare(
    name: &str,
    expected_files: &[(&str, &str)],
    halves: &'static [&'static str],
) -> Verdict {
    let root = scratch_repository(name, expected_files);

    run_oracle(&root, &Selection::default(), &Recording { halves }).unwrap()
}

/// The files the run fails on.
fn failing_files(verdict: &Verdict) -> Vec<&str> {
    verdict
        .failing_files
        .files()
        .iter()
        .map(|file| file.first.file.as_str())
        .collect()
}

#[test]
fn the_recorded_halves_and_schema_calls_match() {
    let calls = schema_calls_text(BIG_INTEGER);
    let verdict = compare(
        "planned-match",
        &[(SCHEMAS_DELTA, "{}\n"), (SCHEMA_CALLS, &calls)],
        &["tree.schemas"],
    );

    assert!(verdict.passed(), "{verdict}");
}

#[test]
fn a_bigint_rounded_in_the_arguments_of_a_schema_call_fails() {
    let calls = schema_calls_text(ROUNDED_BIG_INTEGER);
    let verdict = compare(
        "planned-rounded",
        &[(SCHEMAS_DELTA, "{}\n"), (SCHEMA_CALLS, &calls)],
        &["tree.schemas"],
    );
    let failure = verdict.first_failure.clone().unwrap();

    assert_eq!(failing_files(&verdict), [SCHEMA_CALLS], "{verdict}");
    assert!(
        failure
            .actual_context
            .iter()
            .any(|line| line.contains(BIG_INTEGER)),
        "{failure}"
    );
}

#[test]
fn a_recorded_half_with_no_expected_file_fails() {
    let calls = schema_calls_text(BIG_INTEGER);
    let verdict = compare(
        "planned-missing",
        &[(SCHEMAS_DELTA, "{}\n"), (SCHEMA_CALLS, &calls)],
        &["tree.schemas", "tree.nodes"],
    );

    assert_eq!(failing_files(&verdict), [NODES_DELTA], "{verdict}");
}

#[test]
fn an_expected_half_or_schema_calls_file_nobody_records_fails() {
    let calls = schema_calls_text(BIG_INTEGER);
    let verdict = compare(
        "planned-extra",
        &[
            (SCHEMAS_DELTA, "{}\n"),
            (NODES_DELTA, "{}\n"),
            (SCHEMA_CALLS, &calls),
            ("schema-calls/gone.json", "[]\n"),
        ],
        &["tree.schemas"],
    );

    assert_eq!(
        failing_files(&verdict),
        [NODES_DELTA, "schema-calls/gone.json"],
        "{verdict}"
    );
}

#[test]
fn a_diagnostics_file_of_a_half_that_reported_nothing_fails() {
    let calls = schema_calls_text(BIG_INTEGER);
    let verdict = compare(
        "planned-empty-report",
        &[
            (SCHEMAS_DELTA, "{}\n"),
            (SCHEMAS_DIAGNOSTICS, "[]\n"),
            (SCHEMA_CALLS, &calls),
        ],
        &["tree.schemas"],
    );

    assert_eq!(failing_files(&verdict), [SCHEMAS_DIAGNOSTICS], "{verdict}");
}

#[test]
fn the_halves_of_a_fixture_excluded_from_halves_fail() {
    let root = scratch_repository("planned-excluded", &[(SCHEMAS_DELTA, "{}\n")]);

    std::fs::write(
        root.join("scripts/oracle/excluded.json"),
        r#"{ "fixtures": {}, "halves": { "one": "no half runs" } }"#,
    )
    .unwrap();

    let verdict = run_oracle(
        &root,
        &Selection::default(),
        &Recording {
            halves: &["tree.schemas"],
        },
    )
    .unwrap();

    assert_eq!(failing_files(&verdict), [SCHEMAS_DELTA], "{verdict}");
}
