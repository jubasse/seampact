//! A whole oracle run over the committed fixtures with test subjects.

#![cfg(test)]

mod support;

use std::cell::RefCell;
use std::sync::Mutex;
use std::time::Duration;

use seampact_json::JsonValue;
use seampact_oracle::{
    BlessSummary, ComparedFile, Compilation, CompiledApi, DIFFERENCES_FILE, DifferenceLedger,
    ExpectedFilesUse, Fixture, FixtureGlob, HalfInput, HalfOutput, MatchOutcome, Mismatch,
    MismatchKind, OracleSubject, OutputFile, OutputKind, RecordedCall, RuleIdRegistry, Selection,
    SubjectAnswer, read_differences, run_oracle, write_blessed_files,
};
use support::{
    ExpectedFilesSubject, SCRATCH_FIXTURE, repository_root, scratch_repository, unchanged,
};

/// A fixture whose expected diagnostics hold an error with a message.
const FIXTURE_WITH_DIAGNOSTICS: &str = "scale/notify";

/// A subject with no stage ported.
struct NothingPorted;

impl OracleSubject for NothingPorted {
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
        SubjectAnswer::NotPorted
    }

    fn replay_schema_calls(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<Vec<Option<JsonValue>>> {
        SubjectAnswer::NotPorted
    }

    fn rule_id_registry(&self) -> RuleIdRegistry {
        RuleIdRegistry::empty()
    }
}

/// The Rust port's exact integers in place of the rounded ones of the TS oracle.
fn exact_big_integers(_name: &str, text: &str) -> String {
    text.replace("9223372036854776000", "9223372036854775807")
        .replace("9007199254740992", "9007199254740993")
}

/// The api of an origin copied from another api written first, as the Rust port writes it where
/// the TS oracle appended it last.
fn origin_api_first(_name: &str, text: &str) -> String {
    [("internal", "svc"), ("app", "tasks")]
        .iter()
        .fold(text.to_owned(), |rewritten, (surface, api)| {
            rewritten.replace(
                &format!(
                    "\"layer\": \"api\",\n                \"pointer\": \"/surfaces/{surface}/routes/getTask/relays\",\n                \"api\": \"{api}\"\n"
                ),
                &format!(
                    "\"api\": \"{api}\",\n                \"layer\": \"api\",\n                \"pointer\": \"/surfaces/{surface}/routes/getTask/relays\"\n"
                ),
            )
        })
}

/// The exact integers, and the IR written with tabs in place of two spaces.
fn exact_integers_in_tab_indented_ir(name: &str, text: &str) -> String {
    let exact = exact_big_integers(name, text);

    if !name.starts_with("ir/") {
        return exact;
    }

    let lines: Vec<String> = exact
        .lines()
        .map(|line| {
            let content = line.trim_start_matches(' ');
            let indent_width = line.len() - content.len();

            format!("{}{content}", "\t".repeat(indent_width / 2))
        })
        .collect();

    format!("{}\n", lines.join("\n"))
}

/// One diagnostics message changed in one fixture.
fn one_changed_message(name: &str, text: &str) -> String {
    if name == "diagnostics.json" && text.contains("\"message\": ") {
        return text.replacen("\"message\": \"", "\"message\": \"Changed: ", 1);
    }

    text.to_owned()
}

#[test]
fn a_subject_with_nothing_ported_passes_and_counts_every_fixture_not_ported() {
    let verdict = run_oracle(&repository_root(), &Selection::default(), &NothingPorted).unwrap();

    assert!(verdict.fixtures > 0);
    assert_eq!(verdict.not_ported, verdict.fixtures);
    assert_eq!(verdict.compared(), 0);
    assert!(verdict.passed(), "{verdict}");
    assert!(verdict.to_string().contains("\nrule ids: 0 of "));
}

#[test]
fn the_expected_files_themselves_all_match_and_leave_only_stale_differences() {
    let subject = ExpectedFilesSubject {
        repository_root: repository_root(),
        rewrite: unchanged,
    };

    let verdict = run_oracle(&repository_root(), &Selection::default(), &subject).unwrap();

    assert_eq!(verdict.matching, verdict.fixtures);
    assert_eq!(verdict.first_failure, None);
    assert!(
        verdict
            .problems
            .iter()
            .all(|problem| problem.starts_with("difference ")
                && problem.ends_with(
                    " matched no mismatch: delete it from fixtures/expected/differences.yaml"
                )),
        "{verdict}"
    );

    let service_calls = verdict.service_calls.unwrap();

    assert!(service_calls.total > 0);
    assert_eq!(service_calls.matched, service_calls.total, "{verdict}");
}

#[test]
fn the_exact_integers_of_the_rust_port_are_accepted_by_the_committed_differences() {
    let subject = ExpectedFilesSubject {
        repository_root: repository_root(),
        rewrite: exact_big_integers,
    };
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new("big-integers/**")),
        half: None,
        ..Selection::default()
    };

    let verdict = run_oracle(&repository_root(), &selection, &subject).unwrap();

    assert!(verdict.passed(), "{verdict}");
    assert_eq!(verdict.matching, verdict.fixtures);
}

#[test]
fn an_origin_with_its_api_first_is_accepted_by_the_committed_differences() {
    let subject = ExpectedFilesSubject {
        repository_root: repository_root(),
        rewrite: origin_api_first,
    };
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new("rules/workspace-relay-cycle")),
        half: None,
        ..Selection::default()
    };

    let verdict = run_oracle(&repository_root(), &selection, &subject).unwrap();

    assert!(verdict.passed(), "{verdict}");
    assert_eq!(verdict.matching, verdict.fixtures);
}

#[test]
fn an_accepted_value_does_not_excuse_other_bytes_of_the_file() {
    let subject = ExpectedFilesSubject {
        repository_root: repository_root(),
        rewrite: exact_integers_in_tab_indented_ir,
    };
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new("big-integers/**")),
        half: None,
        ..Selection::default()
    };

    let verdict = run_oracle(&repository_root(), &selection, &subject).unwrap();
    let failure = verdict.first_failure.clone().unwrap();

    assert!(!verdict.passed(), "{verdict}");
    assert_eq!((verdict.fixtures, verdict.differing), (1, 1));
    assert!(failure.file.starts_with("ir/"), "{failure}");
    assert_eq!(failure.pointer, None);
    assert_eq!(
        failure.summary,
        "the text differs beyond the values (layout, string escapes or number notation)"
    );
}

#[test]
fn one_changed_value_is_the_first_mismatch_at_its_pointer() {
    let subject = ExpectedFilesSubject {
        repository_root: repository_root(),
        rewrite: one_changed_message,
    };
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new(FIXTURE_WITH_DIAGNOSTICS)),
        half: None,
        ..Selection::default()
    };

    let verdict = run_oracle(&repository_root(), &selection, &subject).unwrap();
    let failure = verdict.first_failure.clone().unwrap();

    assert_eq!(verdict.fixtures, 1);
    assert_eq!(verdict.differing, 1);
    assert_eq!(failure.fixture, FIXTURE_WITH_DIAGNOSTICS);
    assert_eq!(failure.file, "diagnostics.json");
    assert_eq!(
        failure.pointer.as_deref(),
        Some("/apis/0/diagnostics/0/message")
    );
    assert_eq!(
        failure.summary,
        "the value at /apis/0/diagnostics/0/message differs"
    );
    assert!(
        failure
            .actual_context
            .iter()
            .any(|line| line.contains("\"message\": \"Changed: ")),
        "{failure}"
    );
}

#[test]
fn a_half_run_compares_that_half_only() {
    let subject = ExpectedFilesSubject {
        repository_root: repository_root(),
        rewrite: exact_big_integers,
    };
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new("big-integers/**")),
        half: Some("derive.errors".to_owned()),
        ..Selection::default()
    };

    let verdict = run_oracle(&repository_root(), &selection, &subject).unwrap();

    assert!(verdict.passed(), "{verdict}");
    assert_eq!((verdict.fixtures, verdict.matching), (1, 1));
}

#[test]
fn a_glob_matching_no_fixture_and_an_unknown_half_are_usage_errors() {
    let no_fixture = Selection {
        fixture_glob: Some(FixtureGlob::new("no-such-fixture")),
        half: None,
        ..Selection::default()
    };
    let no_half = Selection {
        fixture_glob: None,
        half: Some("no.such-half".to_owned()),
        ..Selection::default()
    };

    for selection in [no_fixture, no_half] {
        let error = run_oracle(&repository_root(), &selection, &NothingPorted).unwrap_err();

        assert!(error.is_usage(), "{error}");
    }
}

/// What one `run_half` call received: the api, the half, the halves before it, and the other
/// apis with their delta counts.
type HalfCall = (String, String, Vec<String>, Vec<(String, usize, bool)>);

/// A subject that records the input of every half it is asked to run.
struct HalfInputRecorder {
    calls: RefCell<Vec<HalfCall>>,
    previous_deltas: RefCell<Vec<JsonValue>>,
}

impl OracleSubject for HalfInputRecorder {
    fn compile(&self, _fixture: &Fixture) -> SubjectAnswer<Compilation> {
        SubjectAnswer::NotPorted
    }

    fn run_half(
        &self,
        _fixture: &Fixture,
        api: &str,
        half: &str,
        input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<HalfOutput> {
        let halves_before = input
            .deltas_before
            .iter()
            .map(|expected| expected.half.clone())
            .collect();
        let other_apis = input
            .other_apis
            .iter()
            .map(|other| {
                (
                    other.api.to_owned(),
                    other.deltas.len(),
                    other.expected_ir.is_some(),
                )
            })
            .collect();

        if let Some(previous) = input.deltas_before.last() {
            self.previous_deltas
                .borrow_mut()
                .push(previous.delta.clone());
        }

        self.calls
            .borrow_mut()
            .push((api.to_owned(), half.to_owned(), halves_before, other_apis));

        SubjectAnswer::NotPorted
    }

    fn replay_schema_calls(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<Vec<Option<JsonValue>>> {
        SubjectAnswer::NotPorted
    }

    fn rule_id_registry(&self) -> RuleIdRegistry {
        RuleIdRegistry::empty()
    }
}

#[test]
fn a_half_starts_from_the_expected_halves_before_it_and_the_other_apis_deltas() {
    let subject = HalfInputRecorder {
        calls: RefCell::new(Vec::new()),
        previous_deltas: RefCell::new(Vec::new()),
    };
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new("scale")),
        half: Some("access.identity".to_owned()),
        ..Selection::default()
    };

    let verdict = run_oracle(&repository_root(), &selection, &subject).unwrap();
    let calls = subject.calls.borrow();
    let scale_calls: Vec<&HalfCall> = calls.iter().take(3).collect();

    assert_eq!(verdict.not_ported, verdict.fixtures);
    assert_eq!(
        scale_calls,
        ["billing", "inventory", "notify"]
            .map(|api| {
                let other_apis = ["billing", "inventory", "notify"]
                    .into_iter()
                    .filter(|other| *other != api)
                    .map(|other| (other.to_owned(), 6, true))
                    .collect();

                (
                    api.to_owned(),
                    "access.identity".to_owned(),
                    vec!["tree.schemas".to_owned(), "tree.nodes".to_owned()],
                    other_apis,
                )
            })
            .iter()
            .collect::<Vec<_>>()
    );

    let billing_tree_nodes = std::fs::read_to_string(
        repository_root().join("fixtures/expected/scale/halves/billing/02-tree.nodes.json"),
    )
    .unwrap();

    assert_eq!(
        subject.previous_deltas.borrow().first(),
        Some(&serde_json::from_str::<JsonValue>(&billing_tree_nodes).unwrap())
    );
}

/// A subject that breaks on every fixture and every half.
struct AlwaysBreaks;

impl OracleSubject for AlwaysBreaks {
    fn compile(&self, _fixture: &Fixture) -> SubjectAnswer<Compilation> {
        SubjectAnswer::InternalError {
            message: "the tree stage broke".to_owned(),
        }
    }

    fn run_half(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _half: &str,
        _input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<HalfOutput> {
        SubjectAnswer::InternalError {
            message: "the half broke".to_owned(),
        }
    }

    fn replay_schema_calls(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<Vec<Option<JsonValue>>> {
        SubjectAnswer::NotPorted
    }

    fn rule_id_registry(&self) -> RuleIdRegistry {
        RuleIdRegistry::empty()
    }
}

#[test]
fn an_internal_error_of_the_subject_fails_the_run_naming_the_fixture() {
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new(FIXTURE_WITH_DIAGNOSTICS)),
        half: None,
        ..Selection::default()
    };

    let verdict = run_oracle(&repository_root(), &selection, &AlwaysBreaks).unwrap();

    assert!(!verdict.passed(), "{verdict}");
    assert_eq!(verdict.differing, 1);
    assert_eq!(
        verdict.problems.first().map(String::as_str),
        Some("internal error in scale/notify: the tree stage broke")
    );
}

#[test]
fn an_internal_error_of_a_half_names_the_fixture_the_api_and_the_half() {
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new("scale")),
        half: Some("tree.nodes".to_owned()),
        ..Selection::default()
    };

    let verdict = run_oracle(&repository_root(), &selection, &AlwaysBreaks).unwrap();

    assert!(!verdict.passed(), "{verdict}");
    assert_eq!(
        verdict.problems.first().map(String::as_str),
        Some("internal error in scale (api billing, half tree.nodes): the half broke")
    );
}

#[test]
fn an_expected_file_that_is_no_json_fails_the_run_naming_the_fixture_and_the_file() {
    let root = scratch_repository(
        "lone-surrogate",
        &[("diagnostics.json", r#"{ "workspace": ["\ud800"] }"#)],
    );

    let error = run_oracle(&root, &Selection::default(), &NothingPorted).unwrap_err();
    let message = error.to_string();

    assert!(!error.is_usage(), "{message}");
    assert!(
        message.contains(&format!("{SCRATCH_FIXTURE}/diagnostics.json")),
        "{message}"
    );
}

#[test]
fn an_expected_file_under_halves_with_no_half_name_is_a_problem() {
    let root = scratch_repository(
        "misnamed-half",
        &[
            ("diagnostics.json", "{}"),
            ("halves/one/01-tree.nodes.json", "{}"),
            ("halves/one/notes.json", "{}"),
            ("halves/stray.json", "{}"),
        ],
    );

    let verdict = run_oracle(&root, &Selection::default(), &NothingPorted).unwrap();

    assert!(!verdict.passed(), "{verdict}");
    assert_eq!(
        verdict.problems,
        [
            "expected/one/halves/one/notes.json is not named halves/<api>/<NN>-<half>.json: rename or delete it",
            "expected/one/halves/stray.json is not named halves/<api>/<NN>-<half>.json: rename or delete it"
        ]
    );
}

/// A subject that takes its time on every compile.
struct SlowSubject {
    delay: Duration,
}

impl OracleSubject for SlowSubject {
    fn compile(&self, _fixture: &Fixture) -> SubjectAnswer<Compilation> {
        std::thread::sleep(self.delay);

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
        SubjectAnswer::NotPorted
    }

    fn replay_schema_calls(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<Vec<Option<JsonValue>>> {
        SubjectAnswer::NotPorted
    }

    fn rule_id_registry(&self) -> RuleIdRegistry {
        RuleIdRegistry::empty()
    }
}

/// The fixtures the time limit action was called for.
static FIXTURES_OVER_THE_LIMIT: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn note_fixture_over_the_limit(fixture: &str, _limit: Duration) {
    FIXTURES_OVER_THE_LIMIT
        .lock()
        .unwrap()
        .push(fixture.to_owned());
}

#[test]
fn a_slow_subject_fails_the_run_naming_the_fixture_and_calls_the_time_limit_action() {
    let subject = SlowSubject {
        delay: Duration::from_millis(400),
    };
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new("big-integers/above-2-pow-53")),
        fixture_time_limit: Some(Duration::from_millis(50)),
        on_time_limit: Some(note_fixture_over_the_limit),
        ..Selection::default()
    };

    let verdict = run_oracle(&repository_root(), &selection, &subject).unwrap();

    assert!(!verdict.passed(), "{verdict}");
    assert!(
        verdict
            .problems
            .iter()
            .any(|problem| problem.starts_with("big-integers/above-2-pow-53 took ")),
        "{verdict}"
    );
    assert_eq!(
        *FIXTURES_OVER_THE_LIMIT.lock().unwrap(),
        ["big-integers/above-2-pow-53"]
    );
}

#[test]
fn a_subject_within_the_time_limit_passes() {
    let subject = SlowSubject {
        delay: Duration::from_millis(1),
    };
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new("big-integers/above-2-pow-53")),
        fixture_time_limit: Some(Duration::from_secs(60)),
        ..Selection::default()
    };

    let verdict = run_oracle(&repository_root(), &selection, &subject).unwrap();

    assert!(verdict.passed(), "{verdict}");
}

/// The committed differences judging a changed text of a CLI case: the case's expected value at
/// `pointer` of the output, against the Rust CLI's wording.
fn committed_outcome_for_cli_text(
    fixture: &str,
    output: OutputKind,
    pointer: &str,
    expected: &str,
    actual: &str,
) -> MatchOutcome {
    let root = repository_root();
    let differences = read_differences(&root, &root.join(DIFFERENCES_FILE)).unwrap();
    let file = OutputFile {
        output,
        api: None,
        half: None,
    };
    let compared = ComparedFile {
        fixture,
        file: &file,
    };
    let mismatch = Mismatch {
        pointer: Some(pointer.to_owned()),
        kind: MismatchKind::Value,
        expected: Some(serde_json::Value::String(expected.to_owned())),
        actual: Some(serde_json::Value::String(actual.to_owned())),
    };
    let mut ledger = DifferenceLedger::new(differences.differences);

    ledger.record_compared(compared);
    ledger.take(compared, &mismatch)
}

#[test]
fn the_config_yaml_syntax_wording_of_the_rust_cli_is_accepted_by_the_committed_differences() {
    for fixture in ["cli/config-yaml-tab", "cli/config-yaml-flow"] {
        assert_eq!(
            committed_outcome_for_cli_text(
                fixture,
                OutputKind::CliStderr,
                "/stderr/0",
                "config.yaml.syntax: broken.config.txt:2:1: Flow map in block collection must be sufficiently indented and end with a }. Fix: Correct the YAML at that position.",
                "config.yaml.syntax: broken.config.txt:2:1: invalid indentation in flow construct. Fix: Correct the YAML at that position.",
            ),
            MatchOutcome::Accepted,
            "{fixture}"
        );
        assert_eq!(
            committed_outcome_for_cli_text(
                fixture,
                OutputKind::CliConfig,
                "/result/problems/0/message",
                "Flow map in block collection must be sufficiently indented and end with a }.",
                "invalid indentation in flow construct.",
            ),
            MatchOutcome::Accepted,
            "{fixture}"
        );
    }
}

#[test]
fn the_tab_indentation_column_of_the_rust_cli_is_accepted_by_the_committed_differences() {
    assert_eq!(
        committed_outcome_for_cli_text(
            "cli/config-yaml-tab",
            OutputKind::CliConfig,
            "/result/problems/0/where",
            "broken.config.txt:2:1",
            "broken.config.txt:2:2",
        ),
        MatchOutcome::Accepted
    );
}

#[test]
fn the_baseline_parse_wording_of_the_rust_cli_is_accepted_by_the_committed_differences() {
    assert_eq!(
        committed_outcome_for_cli_text(
            "cli/diff-against-not-json",
            OutputKind::CliStderr,
            "/stderr/0",
            "diff.against.invalid: '<root>/baseline/notes.ir.json' is not JSON (Unexpected token 'o', \"not json\" is not valid JSON). Fix: Pass `--against` an IR file.",
            "diff.against.invalid: '<root>/baseline/notes.ir.json' is not JSON (expected ident at line 1 column 2). Fix: Pass `--against` an IR file.",
        ),
        MatchOutcome::Accepted
    );
}

#[test]
fn the_baseline_schema_wording_of_the_rust_cli_is_accepted_by_the_committed_differences() {
    assert_eq!(
        committed_outcome_for_cli_text(
            "cli/diff-against-invalid-ir",
            OutputKind::CliStderr,
            "/stderr/0",
            "diff.against.invalid: '<root>/baseline/notes.ir.json' is not valid under the IR JSON Schema: at '' must have required property 'irVersion'.",
            "diff.against.invalid: '<root>/baseline/notes.ir.json' is not valid under the IR JSON Schema: at '' \"irVersion\" is a required property.",
        ),
        MatchOutcome::Accepted
    );
}

#[test]
fn a_diagnostic_file_path_from_the_config_directory_is_accepted_by_the_committed_differences() {
    assert_eq!(
        committed_outcome_for_cli_text(
            "cli/compile-error",
            OutputKind::CliStderr,
            "/stderr/1",
            "api.yaml:7:3: error seampact/validate/invalid-value: 'kind' is 'nonsense', not one of its values. Fix: Write one of \"product\", \"service\".",
            "contract/api.yaml:7:3: error seampact/validate/invalid-value: 'kind' is 'nonsense', not one of its values. Fix: Write one of \"product\", \"service\".",
        ),
        MatchOutcome::Accepted
    );
}

#[test]
fn the_source_directory_heading_from_the_config_directory_is_accepted_by_the_committed_differences()
{
    assert_eq!(
        committed_outcome_for_cli_text(
            "cli/compile-error",
            OutputKind::CliStderr,
            "/stderr/0",
            "In source 'notes' (<root>/contract):",
            "In source 'notes' (contract):",
        ),
        MatchOutcome::Accepted
    );
}

#[test]
fn a_refused_local_source_directory_from_the_config_directory_is_accepted_by_the_committed_differences()
 {
    assert_eq!(
        committed_outcome_for_cli_text(
            "cli/compile-local-refused",
            OutputKind::CliStderr,
            "/stderr/0",
            "config.source.local: source 'notes': The source 'notes' is a local path (<root>/contract), and local sources are refused here (SEAMPACT_ALLOW_LOCAL=false). Fix: Use a pinned bundle source instead.",
            "config.source.local: source 'notes': The source 'notes' is a local path (contract), and local sources are refused here (SEAMPACT_ALLOW_LOCAL=false). Fix: Use a pinned bundle source instead.",
        ),
        MatchOutcome::Accepted
    );
}

/// A subject whose compiler answers none of the expected files of the scratch fixture, and names
/// the build in a diagnostic.
struct NewOutputs;

impl OracleSubject for NewOutputs {
    fn compile(&self, _fixture: &Fixture) -> SubjectAnswer<Compilation> {
        let written_by = format!("written by seampact {}", env!("CARGO_PKG_VERSION"));

        SubjectAnswer::Ported(Compilation {
            diagnostics: JsonValue::Array(vec![JsonValue::text(&written_by)]),
            apis: vec![CompiledApi {
                api: "tasks".to_owned(),
                ir: Some("{\n  \"new\": true\n}\n".to_owned()),
                source_map: None,
            }],
        })
    }

    fn run_half(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _half: &str,
        _input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<HalfOutput> {
        SubjectAnswer::NotPorted
    }

    fn replay_schema_calls(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<Vec<Option<JsonValue>>> {
        SubjectAnswer::NotPorted
    }

    fn rule_id_registry(&self) -> RuleIdRegistry {
        RuleIdRegistry::empty()
    }
}

fn blessing_selection() -> Selection {
    Selection {
        expected_files: ExpectedFilesUse::Bless,
        ..Selection::default()
    }
}

#[test]
fn a_blessed_run_writes_what_the_subject_answers_and_then_matches_it() {
    let root = scratch_repository(
        "bless",
        &[("diagnostics.json", "[]\n"), ("ir/gone.json", "{}\n")],
    );
    let expected_directory = root.join("fixtures/expected").join(SCRATCH_FIXTURE);

    let verdict = run_oracle(&root, &blessing_selection(), &NewOutputs).unwrap();

    assert!(verdict.passed(), "{verdict}");

    let summary = write_blessed_files(verdict.blessed).unwrap();

    assert_eq!(
        summary,
        BlessSummary {
            added: 1,
            changed: 2,
            removed: 1,
            unchanged: 0,
        },
        "ir/tasks.json is added, diagnostics.json and the rule coverage change, ir/gone.json goes"
    );
    assert_eq!(
        std::fs::read_to_string(expected_directory.join("diagnostics.json")).unwrap(),
        "[\n  \"written by seampact <version>\"\n]\n"
    );

    let compared = run_oracle(&root, &Selection::default(), &NewOutputs).unwrap();

    assert!(compared.passed(), "{compared}");
}

#[test]
fn a_blessed_run_fails_on_a_fixture_that_is_not_ported() {
    let root = scratch_repository("bless-not-ported", &[("diagnostics.json", "[]\n")]);

    let verdict = run_oracle(&root, &blessing_selection(), &NothingPorted).unwrap();

    assert!(!verdict.passed(), "{verdict}");
    assert_eq!(verdict.problems, ["cannot bless one: it is not ported"]);
}
