//! A whole oracle run over the committed fixtures with test subjects.

#![cfg(test)]

mod support;

use std::cell::RefCell;
use std::sync::Mutex;
use std::time::Duration;

use camino::Utf8PathBuf;
use seampact_diagnostics::RuleId;
use seampact_json::JsonValue;
use seampact_oracle::{
    ApiRecord, BlessSession, BlessSummary, Compilation, CompiledApi, ExpectedFilesUse, Fixture,
    FixtureGlob, HalfInput, HalfOutput, OracleSubject, RecordedCall, RuleIdRegistry, Selection,
    StagePorting, StageRuleIds, SubjectAnswer, run_oracle,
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

/// The IR written with tabs in place of two spaces.
fn tab_indented_ir(name: &str, text: &str) -> String {
    if !name.starts_with("ir/") {
        return text.to_owned();
    }

    let lines: Vec<String> = text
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
fn the_expected_files_themselves_all_match() {
    let subject = ExpectedFilesSubject {
        repository_root: repository_root(),
        rewrite: unchanged,
    };

    let verdict = run_oracle(&repository_root(), &Selection::default(), &subject).unwrap();

    assert!(verdict.passed(), "{verdict}");
    assert_eq!(verdict.matching, verdict.fixtures);

    let service_calls = verdict.service_calls.unwrap();

    assert!(service_calls.total > 0);
    assert_eq!(service_calls.matched, service_calls.total, "{verdict}");
}

#[test]
fn a_layout_change_alone_fails_the_comparison() {
    let subject = ExpectedFilesSubject {
        repository_root: repository_root(),
        rewrite: tab_indented_ir,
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
        rewrite: tab_indented_ir,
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

    fn record_halves(&self, _fixture: &Fixture) -> SubjectAnswer<Vec<ApiRecord>> {
        SubjectAnswer::Ported(Vec::new())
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

    let summary = BlessSession::default().write(verdict.blessed).unwrap();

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
    assert_eq!(
        verdict.problems,
        [
            "cannot bless one: it is not ported",
            "cannot bless one (halves): it is not ported"
        ]
    );
}

/// A compiler whose machine lacks a pack: the fixture stops at the load stage.
struct MissingPack;

impl OracleSubject for MissingPack {
    fn compile(&self, _fixture: &Fixture) -> SubjectAnswer<Compilation> {
        let diagnostics =
            serde_json::from_str(r#"[{ "rule": "seampact/load/pack-not-found" }]"#).unwrap();

        SubjectAnswer::Ported(Compilation {
            diagnostics,
            apis: Vec::new(),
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

    fn record_halves(&self, _fixture: &Fixture) -> SubjectAnswer<Vec<ApiRecord>> {
        SubjectAnswer::Ported(Vec::new())
    }

    fn rule_id_registry(&self) -> RuleIdRegistry {
        RuleIdRegistry::empty()
    }
}

#[test]
fn a_blessed_run_fails_on_a_pack_that_is_not_installed() {
    let root = scratch_repository("bless-pack-not-found", &[("diagnostics.json", "[]\n")]);

    let verdict = run_oracle(&root, &blessing_selection(), &MissingPack).unwrap();

    assert!(!verdict.passed(), "{verdict}");
    assert!(
        verdict
            .problems
            .iter()
            .any(|problem| problem.contains("pnpm install")),
        "{verdict}"
    );
}

const EMPTY_PATH_RULE: &str = "seampact/load/path-empty";

const ESCAPING_PATH_RULE: &str = "seampact/load/path-escape";

/// A compiler declaring two rules and reporting `rule` on its one fixture.
struct ReportsRule {
    rule: &'static str,
}

impl OracleSubject for ReportsRule {
    fn compile(&self, _fixture: &Fixture) -> SubjectAnswer<Compilation> {
        SubjectAnswer::Ported(Compilation {
            diagnostics: serde_json::from_str(&reported(self.rule)).unwrap(),
            apis: Vec::new(),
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

    fn record_halves(&self, _fixture: &Fixture) -> SubjectAnswer<Vec<ApiRecord>> {
        SubjectAnswer::Ported(Vec::new())
    }

    fn rule_id_registry(&self) -> RuleIdRegistry {
        const RULES: &[RuleId] = &[
            RuleId::from_static(EMPTY_PATH_RULE),
            RuleId::from_static(ESCAPING_PATH_RULE),
        ];

        RuleIdRegistry {
            stages: vec![StageRuleIds {
                stage: "load",
                rule_ids: RULES,
            }],
            porting: StagePorting::Partial,
        }
    }
}

/// The diagnostics text of a fixture reporting `rule`.
fn reported(rule: &str) -> String {
    format!("[\n  {{\n    \"rule\": \"{rule}\"\n  }}\n]\n")
}

/// The coverage file as a bless writes it, each rule with the fixtures listed.
fn coverage_text(empty_path: &str, escaping_path: &str) -> String {
    format!(
        "{{\n  \"{EMPTY_PATH_RULE}\": {empty_path},\n  \"{ESCAPING_PATH_RULE}\": {escaping_path}\n}}\n"
    )
}

/// A scratch repository whose fixture reports the empty path rule, under `coverage`.
fn coverage_repository(name: &str, coverage: &str) -> Utf8PathBuf {
    let root = scratch_repository(name, &[("diagnostics.json", &reported(EMPTY_PATH_RULE))]);

    std::fs::write(root.join("fixtures/expected/rule-coverage.json"), coverage).unwrap();

    root
}

#[test]
fn a_whole_comparison_holds_each_rule_id_to_the_fixtures_reporting_it() {
    let subject = ReportsRule {
        rule: EMPTY_PATH_RULE,
    };
    let listed = "[\n    \"one\"\n  ]";

    let root = coverage_repository("coverage-exact", &coverage_text(listed, "[]"));
    let verdict = run_oracle(&root, &Selection::default(), &subject).unwrap();

    assert!(verdict.passed(), "{verdict}");

    for (name, coverage, rule) in [
        (
            "coverage-uncovered",
            coverage_text("[]", "[]"),
            EMPTY_PATH_RULE,
        ),
        (
            "coverage-lost",
            coverage_text(listed, listed),
            ESCAPING_PATH_RULE,
        ),
    ] {
        let root = coverage_repository(name, &coverage);
        let verdict = run_oracle(&root, &Selection::default(), &subject).unwrap();

        assert!(!verdict.passed(), "{name}: {verdict}");
        assert_eq!(verdict.problems.len(), 1, "{name}: {verdict}");
        assert!(verdict.problems[0].contains(rule), "{name}: {verdict}");
    }

    let root = coverage_repository(
        "coverage-layout",
        &coverage_text(listed, "[]").replace('\n', ""),
    );
    let verdict = run_oracle(&root, &Selection::default(), &subject).unwrap();

    assert!(!verdict.passed(), "{verdict}");
}

#[test]
fn a_globbed_bless_changing_the_rule_ids_asks_for_a_whole_bless() {
    let coverage = coverage_text("[\n    \"one\"\n  ]", "[]");
    let selection = Selection {
        fixture_glob: Some(FixtureGlob::new("one")),
        ..blessing_selection()
    };

    for (name, rule, expected_notes) in [
        ("coverage-kept", EMPTY_PATH_RULE, 0),
        ("coverage-changed", ESCAPING_PATH_RULE, 1),
    ] {
        let root = coverage_repository(name, &coverage);
        let verdict = run_oracle(&root, &selection, &ReportsRule { rule }).unwrap();

        assert!(verdict.passed(), "{name}: {verdict}");
        assert_eq!(verdict.notes.len(), expected_notes, "{name}: {verdict}");
        assert_eq!(
            verdict.to_string().contains("needs a whole bless"),
            expected_notes > 0,
            "{name}: {verdict}"
        );
    }
}

#[test]
fn an_expected_directory_no_fixture_owns_fails_a_whole_comparison() {
    for entry in ["halves", "schema-calls", "ir", "source-map"] {
        let root = scratch_repository(&format!("unowned-{entry}"), &[("diagnostics.json", "[]\n")]);
        let unowned_entry = root.join("fixtures/expected/gone").join(entry);

        std::fs::create_dir_all(&unowned_entry).unwrap();
        std::fs::write(unowned_entry.join("tasks.json"), "{}\n").unwrap();

        let verdict = run_oracle(&root, &Selection::default(), &NothingPorted).unwrap();

        assert_eq!(
            verdict.problems,
            ["expected/gone belongs to no compiled fixture: delete it"],
            "{entry}"
        );
    }
}
