//! One oracle run: every selected fixture compiled by the subject and compared with its expected
//! files, then the whole-tree and rule-id checks.

use std::collections::HashSet;
use std::time::Duration;

use camino::Utf8Path;
use indexmap::IndexMap;
use seampact_json::{JsonObject, JsonValue, indented_json};
use serde_json::Value;

use crate::compare::{Mismatch, MismatchKind, only_in_one, text_mismatches};
use crate::expected::{
    DIAGNOSTICS_FILE, ExpectedFiles, RecordedCall, expected_directory_of, expected_fixture_paths,
    half_delta_file, read_expected_files, read_schema_calls, schema_calls_file,
};
use crate::fixtures::{discover_fixtures, read_excluded};
use crate::missing_pack::missing_pack_problem;
use crate::rule_ids::{ObservedRuleIds, check_rule_ids};
use crate::stabilized::{stabilized_text, with_built_pack_versions};
use crate::time_limit::FixtureTimer;
use crate::verdict::{FirstFailure, ServiceCalls, Verdict};
use crate::{
    ApiDeltas, ApiRecord, BlessedFile, ExcludedFixtures, ExpectedDelta, ExpectedFilesUse, Fixture,
    FixtureGlob, HalfInput, OracleError, OracleSubject, OutputFile, OutputKind, RULE_COVERAGE_FILE,
    RuleIdRegistry, SubjectAnswer, TimeLimitAction, rule_id_check,
};

/// What a run compares.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    /// The fixtures, every one when absent.
    pub fixture_glob: Option<FixtureGlob>,
    /// The pass half compared alone, every output when absent.
    pub half: Option<String>,
    /// The time one fixture may take, no limit when absent. A fixture past it fails the run, the
    /// fixture named in the verdict.
    pub fixture_time_limit: Option<Duration>,
    /// Run on a watching thread when a fixture passes the limit and the subject has not returned:
    /// the place to name the fixture and stop a subject that hangs.
    pub on_time_limit: Option<TimeLimitAction>,
    /// Whether the outputs are compared with the expected files or blessed as them.
    pub expected_files: ExpectedFilesUse,
}

impl Selection {
    fn is_whole_run(&self) -> bool {
        self.fixture_glob.is_none() && self.half.is_none()
    }

    fn blesses(&self) -> bool {
        self.expected_files == ExpectedFilesUse::Bless
    }

    fn includes_half(&self, half: &str) -> bool {
        self.half.as_ref().is_none_or(|selected| selected == half)
    }
}

/// The halves directory of a fixture's expected files.
const HALVES_PREFIX: &str = "halves/";

/// The schema service call logs of a fixture's expected files, compared by the service replay.
const SCHEMA_CALLS_PREFIX: &str = "schema-calls/";

/// The half that builds the schema service: the replay of the recorded calls runs with it.
const TREE_SCHEMAS_HALF: &str = "tree.schemas";

/// The extension of a half's delta file.
const DELTA_EXTENSION: &str = ".json";

/// The extension of a half's diagnostics file, which replaces the delta's.
const HALF_DIAGNOSTICS_EXTENSION: &str = ".diagnostics.json";

/// Runs the oracle on the repository at `repository_root` with `subject` as the compiler.
///
/// # Errors
///
/// A usage error when the glob matches no fixture or no selected fixture has the half; otherwise
/// when a repository file cannot be read or is invalid.
pub fn run_oracle(
    repository_root: &Utf8Path,
    selection: &Selection,
    subject: &dyn OracleSubject,
) -> Result<Verdict, OracleError> {
    let excluded = read_excluded(repository_root)?;
    let all_fixtures = discover_fixtures(repository_root)?;
    let selected_fixtures = selected_fixtures(&all_fixtures, &excluded, selection)?;

    let mut run = Run {
        repository_root,
        selection,
        subject,
        excluded: &excluded,
        verdict: Verdict {
            service_calls: selection
                .includes_half(TREE_SCHEMAS_HALF)
                .then(ServiceCalls::default),
            ..Verdict::default()
        },
        observed_rule_ids: ObservedRuleIds::default(),
        uncompiled_fixtures: 0,
    };

    let expected_by_fixture = expected_files_of(repository_root, &selected_fixtures)?;

    refuse_unknown_half(selection, &expected_by_fixture)?;

    let timer = FixtureTimer::start(selection.fixture_time_limit, selection.on_time_limit)?;

    for (fixture, expected_files) in selected_fixtures.iter().zip(&expected_by_fixture) {
        let started = timer.begin(&fixture.path);
        let compared = run.compare_fixture(fixture, expected_files);

        if let Some(overrun) = timer.end(started) {
            run.verdict.problems.push(format!(
                "{} took {:.1} s, over the {:.1} s limit of one fixture",
                fixture.path,
                overrun.elapsed.as_secs_f64(),
                overrun.limit.as_secs_f64()
            ));
        }

        compared?;
    }

    drop(timer);

    if selection.is_whole_run() {
        run.verdict
            .problems
            .extend(tree_problems(repository_root, &all_fixtures, &excluded)?);
    }

    let registry = subject.rule_id_registry();

    run.hold_rule_coverage(&registry, &selected_fixtures)?;

    let rule_ids = if selection.blesses() && selection.is_whole_run() {
        let coverage = run.observed_rule_ids.coverage(&registry);

        run.verdict.blessed.push(BlessedFile::written(
            repository_root.join(RULE_COVERAGE_FILE),
            coverage.text,
        ));
        run.verdict.problems.extend(coverage.problems);

        rule_id_check(&registry, &coverage.rule_ids)
    } else {
        check_rule_ids(repository_root, &registry)?
    };

    run.verdict.rule_ids = Some(rule_ids);

    Ok(run.verdict)
}

fn selected_fixtures(
    all_fixtures: &[Fixture],
    excluded: &ExcludedFixtures,
    selection: &Selection,
) -> Result<Vec<Fixture>, OracleError> {
    let selected: Vec<Fixture> = all_fixtures
        .iter()
        .filter(|fixture| !excluded.fixtures.contains_key(&fixture.path))
        .filter(|fixture| {
            selection
                .fixture_glob
                .as_ref()
                .is_none_or(|glob| glob.matches(&fixture.path))
        })
        .cloned()
        .collect();

    if selected.is_empty() {
        return Err(OracleError::Usage {
            problem: "the glob matches no fixture".to_owned(),
        });
    }

    Ok(selected)
}

/// The expected files of each fixture, every one checked to be JSON: a file no reader can parse
/// fails the run whatever the subject has ported. A first-party pack is read at this version.
fn expected_files_of(
    repository_root: &Utf8Path,
    fixtures: &[Fixture],
) -> Result<Vec<ExpectedFiles>, OracleError> {
    fixtures
        .iter()
        .map(|fixture| {
            let mut expected_files = read_expected_files(repository_root, fixture)?;

            for (name, text) in &mut expected_files {
                serde_json::from_str::<Value>(text).map_err(|source| OracleError::Json {
                    path: expected_directory_of(repository_root, fixture).join(name),
                    source,
                })?;
                *text = with_built_pack_versions(name, text, &fixture.directory);
            }

            Ok(expected_files)
        })
        .collect()
}

fn refuse_unknown_half(
    selection: &Selection,
    expected_by_fixture: &[ExpectedFiles],
) -> Result<(), OracleError> {
    let Some(half) = &selection.half else {
        return Ok(());
    };

    let has_half = expected_by_fixture
        .iter()
        .flat_map(IndexMap::keys)
        .filter_map(|name| OutputFile::of(name))
        .any(|file| file.half.as_ref() == Some(half));

    if has_half {
        return Ok(());
    }

    Err(OracleError::Usage {
        problem: format!("no selected fixture has an expected half {half}"),
    })
}

/// The whole-tree problems: expected outputs of no compiled fixture, `excluded.json` keys naming
/// no fixture.
fn tree_problems(
    repository_root: &Utf8Path,
    all_fixtures: &[Fixture],
    excluded: &ExcludedFixtures,
) -> Result<Vec<String>, OracleError> {
    let known_paths: HashSet<&str> = all_fixtures
        .iter()
        .map(|fixture| fixture.path.as_str())
        .collect();

    let mut problems: Vec<String> = expected_fixture_paths(repository_root)?
        .into_iter()
        .filter(|path| !known_paths.contains(path.as_str()) || excluded.fixtures.contains_key(path))
        .map(|path| format!("expected/{path} belongs to no compiled fixture: delete it"))
        .collect();

    for (list_name, reasons) in [
        ("fixtures", &excluded.fixtures),
        ("halves", &excluded.halves),
    ] {
        problems.extend(
            reasons
                .keys()
                .filter(|path| !known_paths.contains(path.as_str()))
                .map(|path| format!("excluded.json {list_name}: '{path}' names no fixture")),
        );
    }

    Ok(problems)
}

/// The expected deltas of one api in run order, and the file name of each.
#[derive(Debug, Default)]
struct NamedDeltas {
    names: Vec<String>,
    deltas: Vec<ExpectedDelta>,
}

/// One expected delta with its file name and the deltas before it in the same api.
struct DeltaStep<'deltas> {
    name: &'deltas str,
    expected: &'deltas ExpectedDelta,
    before: &'deltas [ExpectedDelta],
}

impl NamedDeltas {
    fn push(&mut self, name: String, delta: ExpectedDelta) {
        self.names.push(name);
        self.deltas.push(delta);
    }

    /// Every delta in run order, each with the ones before it.
    fn steps(&self) -> Vec<DeltaStep<'_>> {
        let mut steps = Vec::new();
        let mut remaining_deltas = self.deltas.as_slice();
        let mut remaining_names = self.names.as_slice();

        while let (Some((expected, before)), Some((name, earlier_names))) =
            (remaining_deltas.split_last(), remaining_names.split_last())
        {
            steps.push(DeltaStep {
                name,
                expected,
                before,
            });
            remaining_deltas = before;
            remaining_names = earlier_names;
        }

        steps.reverse();

        steps
    }
}

/// The state of one run.
struct Run<'run> {
    repository_root: &'run Utf8Path,
    selection: &'run Selection,
    subject: &'run dyn OracleSubject,
    excluded: &'run ExcludedFixtures,
    verdict: Verdict,
    observed_rule_ids: ObservedRuleIds,
    /// The fixtures the subject gave no diagnostics for: the observed rule ids miss theirs.
    uncompiled_fixtures: usize,
}

/// What comparing one fixture's files found.
#[derive(Debug, Default)]
struct FixtureTally {
    compared_files: usize,
    failing_files: usize,
}

impl Run<'_> {
    /// Holds the coverage file to the rule ids the compilations reported: a whole comparison
    /// fails on a difference, a bless of a part of the tree asks for a whole one.
    fn hold_rule_coverage(
        &mut self,
        registry: &RuleIdRegistry,
        selected_fixtures: &[Fixture],
    ) -> Result<(), OracleError> {
        if self.selection.half.is_some() || self.uncompiled_fixtures > 0 {
            return Ok(());
        }

        if self.selection.is_whole_run() {
            if !self.selection.blesses() {
                let differences = self
                    .observed_rule_ids
                    .coverage_differences(self.repository_root, registry)?;

                self.verdict.problems.extend(differences);
            }

            return Ok(());
        }

        if !self.selection.blesses() {
            return Ok(());
        }

        let compiled_fixtures: HashSet<&str> = selected_fixtures
            .iter()
            .map(|fixture| fixture.path.as_str())
            .collect();

        if self
            .observed_rule_ids
            .changes_coverage_of(self.repository_root, &compiled_fixtures)?
        {
            self.verdict
                .notes
                .push(format!("{RULE_COVERAGE_FILE} needs a whole bless"));
        }

        Ok(())
    }

    fn compare_fixture(
        &mut self,
        fixture: &Fixture,
        expected_files: &ExpectedFiles,
    ) -> Result<(), OracleError> {
        let mut tally = FixtureTally::default();

        self.report_misnamed_half_files(fixture, expected_files);

        if self.selection.half.is_none() {
            self.compare_compilation(fixture, expected_files, &mut tally)?;
        }

        self.compare_halves(fixture, expected_files, &mut tally)?;

        self.verdict.fixtures += 1;

        if tally.compared_files == 0 {
            self.verdict.not_ported += 1;
        } else if tally.failing_files == 0 {
            self.verdict.matching += 1;
        } else {
            self.verdict.differing += 1;
        }

        Ok(())
    }

    /// A file under `halves/` that is not `halves/<api>/<NN>-<half>.json` is compared by no path:
    /// it is a problem, never dropped.
    fn report_misnamed_half_files(&mut self, fixture: &Fixture, expected_files: &ExpectedFiles) {
        let misnamed_files = expected_files
            .keys()
            .filter(|name| name.starts_with(HALVES_PREFIX) && OutputFile::of(name).is_none());

        for name in misnamed_files {
            self.verdict.problems.push(format!(
                "expected/{}/{name} is not named halves/<api>/<NN>-<half>.json: rename or delete it",
                fixture.path
            ));
        }

        let orphan_diagnostics_files = expected_files.keys().filter(|name| {
            delta_name_of(name).is_some_and(|delta_name| !expected_files.contains_key(&delta_name))
        });

        for name in orphan_diagnostics_files {
            self.verdict.problems.push(format!(
                "expected/{}/{name} has no delta file beside it: rewrite the fixture's expected files",
                fixture.path
            ));
        }
    }

    fn compare_compilation(
        &mut self,
        fixture: &Fixture,
        expected_files: &ExpectedFiles,
        tally: &mut FixtureTally,
    ) -> Result<(), OracleError> {
        let compilation = match self.subject.compile(fixture) {
            SubjectAnswer::Ported(compilation) => compilation,
            SubjectAnswer::NotPorted => {
                self.uncompiled_fixtures += 1;
                self.refuse_to_bless_not_ported(&fixture.path);

                return Ok(());
            }
            SubjectAnswer::InternalError { message } => {
                self.uncompiled_fixtures += 1;
                self.note_internal_error(&fixture.path, &message, tally);

                return Ok(());
            }
        };

        self.observed_rule_ids
            .note(&fixture.path, &compilation.diagnostics);

        if self.selection.blesses() {
            self.verdict.problems.extend(missing_pack_problem(
                &fixture.path,
                &compilation.diagnostics,
                &self.expected_path(fixture, DIAGNOSTICS_FILE),
            )?);
        }

        let mut actual_files: IndexMap<String, String> = IndexMap::new();

        actual_files.insert(
            DIAGNOSTICS_FILE.to_owned(),
            indented_json(&compilation.diagnostics),
        );

        for compiled_api in compilation.apis {
            if let Some(ir_text) = compiled_api.ir {
                actual_files.insert(format!("ir/{}.json", compiled_api.api), ir_text);
            }

            if let Some(source_map_text) = compiled_api.source_map {
                actual_files.insert(
                    format!("source-map/{}.json", compiled_api.api),
                    source_map_text,
                );
            }
        }

        let compiled_names = expected_files
            .keys()
            .filter(|name| {
                !name.starts_with(HALVES_PREFIX) && !name.starts_with(SCHEMA_CALLS_PREFIX)
            })
            .chain(actual_files.keys())
            .cloned()
            .collect::<indexmap::IndexSet<String>>();

        let mut names: Vec<String> = compiled_names.into_iter().collect();

        names.sort_by(|left, right| seampact_js::cmp_utf16(left, right));

        for name in names {
            let expected_text = expected_files.get(&name).map(String::as_str);
            let actual_text = actual_files.get(&name).map(String::as_str);

            self.compare_file(fixture, &name, expected_text, actual_text, tally)?;
        }

        Ok(())
    }

    /// Compares each half alone, from the expected files before it, then holds the expected files
    /// to what a run of the whole compiler records, unless one half is selected. A bless writes
    /// what is recorded.
    fn compare_halves(
        &mut self,
        fixture: &Fixture,
        expected_files: &ExpectedFiles,
        tally: &mut FixtureTally,
    ) -> Result<(), OracleError> {
        if self.selection.blesses() {
            return self.check_recorded_halves(fixture, expected_files, tally);
        }

        if !self.excluded.halves.contains_key(&fixture.path) {
            self.compare_each_half(fixture, expected_files, tally)?;
        }

        if self.selection.half.is_none() {
            self.check_recorded_halves(fixture, expected_files, tally)?;
        }

        Ok(())
    }

    fn compare_each_half(
        &mut self,
        fixture: &Fixture,
        expected_files: &ExpectedFiles,
        tally: &mut FixtureTally,
    ) -> Result<(), OracleError> {
        let deltas_by_api = self.expected_deltas_by_api(fixture, expected_files)?;

        for (api, deltas) in &deltas_by_api {
            let other_apis: Vec<ApiDeltas<'_>> = deltas_by_api
                .iter()
                .filter(|(other_api, _)| *other_api != api)
                .map(|(other_api, other_deltas)| ApiDeltas {
                    api: other_api,
                    deltas: &other_deltas.deltas,
                    expected_ir: expected_files
                        .get(&format!("ir/{other_api}.json"))
                        .map(String::as_str),
                })
                .collect();
            let calls = self.recorded_calls(fixture, api, expected_files)?;

            for step in deltas.steps() {
                if !self.selection.includes_half(&step.expected.half) {
                    continue;
                }

                let input = HalfInput {
                    deltas_before: step.before,
                    other_apis: other_apis.clone(),
                };

                self.compare_half(fixture, api, &step, &input, &calls, expected_files, tally)?;
            }

            if self.selection.includes_half(TREE_SCHEMAS_HALF) && !calls.is_empty() {
                let input = HalfInput {
                    deltas_before: &[],
                    other_apis,
                };

                self.compare_service_replay(fixture, api, &input, &calls, expected_files, tally)?;
            }
        }

        Ok(())
    }

    /// Compares, or blesses, the halves and schema calls the subject records with the expected
    /// files, over the names of both: neither side has a file alone. A fixture excluded from
    /// halves records none.
    fn check_recorded_halves(
        &mut self,
        fixture: &Fixture,
        expected_files: &ExpectedFiles,
        tally: &mut FixtureTally,
    ) -> Result<(), OracleError> {
        let answer = if self.excluded.halves.contains_key(&fixture.path) {
            SubjectAnswer::Ported(Vec::new())
        } else {
            self.subject.record_halves(fixture)
        };

        let records = match answer {
            SubjectAnswer::Ported(records) => records,
            SubjectAnswer::NotPorted => {
                self.refuse_to_bless_not_ported(&format!("{} (halves)", fixture.path));

                return Ok(());
            }
            SubjectAnswer::InternalError { message } => {
                let at = format!("{} (halves)", fixture.path);

                self.note_internal_error(&at, &message, tally);

                return Ok(());
            }
        };

        let recorded_files = self.recorded_files(fixture, &records)?;

        for (name, recorded_text) in &recorded_files {
            let expected_text = expected_files.get(name).map(String::as_str);

            self.check_recorded_file(
                fixture,
                name,
                expected_text,
                recorded_text.as_deref(),
                tally,
            )?;
        }

        // A run of one half records nothing about the others: it says nothing of their files.
        if self.selection.half.is_some() {
            return Ok(());
        }

        let unrecorded_files = expected_files.iter().filter(|(name, _)| {
            (name.starts_with(HALVES_PREFIX) || name.starts_with(SCHEMA_CALLS_PREFIX))
                && !recorded_files.contains_key(*name)
        });

        for (name, expected_text) in unrecorded_files {
            self.check_recorded_file(fixture, name, Some(expected_text), None, tally)?;
        }

        Ok(())
    }

    /// The expected files `records` give for the selected halves, by name in run order; no text
    /// for the diagnostics file of a half that reported nothing. A bless counts the recorded
    /// calls as matched, which the replay does in a comparison.
    fn recorded_files(
        &mut self,
        fixture: &Fixture,
        records: &[ApiRecord],
    ) -> Result<IndexMap<String, Option<String>>, OracleError> {
        let mut files = IndexMap::new();

        for record in records {
            for (position, half) in (1..).zip(&record.halves) {
                if !self.selection.includes_half(&half.half) {
                    continue;
                }

                let name = half_delta_file(&record.api, position, &half.half);
                let diagnostics_name = self.half_diagnostics_name_of(fixture, &name)?;

                files.insert(name, Some(indented_json(&half.output.delta)));
                files.insert(diagnostics_name, half_report_text(&half.output.diagnostics));
            }

            let calls = &record.schema_calls;

            if calls.is_empty() || !self.selection.includes_half(TREE_SCHEMAS_HALF) {
                continue;
            }

            let answers = calls.iter().map(|call| call.answer.clone()).collect();

            if self.selection.blesses() {
                self.count_service_calls(|counts| {
                    counts.matched += calls.len();
                    counts.total += calls.len();
                });
            }

            files.insert(
                schema_calls_file(&record.api),
                Some(indented_json(&replayed_calls_value(calls, answers))),
            );
        }

        Ok(files)
    }

    /// Compares or blesses one file of [`Self::check_recorded_halves`]; a file its half run alone
    /// already failed is not listed twice.
    fn check_recorded_file(
        &mut self,
        fixture: &Fixture,
        name: &str,
        expected_text: Option<&str>,
        recorded_text: Option<&str>,
        tally: &mut FixtureTally,
    ) -> Result<(), OracleError> {
        if self.verdict.failing_files.holds(&fixture.path, name) {
            return Ok(());
        }

        self.compare_file(fixture, name, expected_text, recorded_text, tally)
    }

    fn half_diagnostics_name_of(
        &self,
        fixture: &Fixture,
        delta_name: &str,
    ) -> Result<String, OracleError> {
        half_diagnostics_name(delta_name).ok_or_else(|| OracleError::Shape {
            path: self.expected_path(fixture, delta_name),
            problem: format!("a delta file name ends with {DELTA_EXTENSION}"),
        })
    }

    /// The recorded schema service calls of `api`, none when the fixture has no file for it.
    fn recorded_calls(
        &self,
        fixture: &Fixture,
        api: &str,
        expected_files: &ExpectedFiles,
    ) -> Result<Vec<RecordedCall>, OracleError> {
        let name = schema_calls_file(api);

        match expected_files.get(&name) {
            Some(text) => read_schema_calls(&self.expected_path(fixture, &name), text),
            None => Ok(Vec::new()),
        }
    }

    /// Compares one half's delta and diagnostics with their expected files.
    #[expect(
        clippy::too_many_arguments,
        reason = "the half's place in the run: the fixture, the api, the step and what it reads"
    )]
    fn compare_half(
        &mut self,
        fixture: &Fixture,
        api: &str,
        step: &DeltaStep<'_>,
        input: &HalfInput<'_>,
        calls: &[RecordedCall],
        expected_files: &ExpectedFiles,
        tally: &mut FixtureTally,
    ) -> Result<(), OracleError> {
        let half = &step.expected.half;

        let output = match self.subject.run_half(fixture, api, half, input, calls) {
            SubjectAnswer::Ported(output) => output,
            SubjectAnswer::NotPorted => {
                let at = format!("{} (api {api}, half {half})", fixture.path);

                self.refuse_to_bless_not_ported(&at);

                return Ok(());
            }
            SubjectAnswer::InternalError { message } => {
                let at = format!("{} (api {api}, half {half})", fixture.path);

                self.note_internal_error(&at, &message, tally);

                return Ok(());
            }
        };

        let expected_delta = expected_files.get(step.name).map(String::as_str);
        let actual_delta = indented_json(&output.delta);

        self.compare_file(
            fixture,
            step.name,
            expected_delta,
            Some(&actual_delta),
            tally,
        )?;

        let diagnostics_name = self.half_diagnostics_name_of(fixture, step.name)?;
        let actual_diagnostics = half_report_text(&output.diagnostics);

        self.compare_file(
            fixture,
            &diagnostics_name,
            expected_files.get(&diagnostics_name).map(String::as_str),
            actual_diagnostics.as_deref(),
            tally,
        )
    }

    /// Answers the recorded calls of `api` with the subject's schema service and compares the
    /// answers with the recorded ones.
    fn compare_service_replay(
        &mut self,
        fixture: &Fixture,
        api: &str,
        input: &HalfInput<'_>,
        calls: &[RecordedCall],
        expected_files: &ExpectedFiles,
        tally: &mut FixtureTally,
    ) -> Result<(), OracleError> {
        let at = format!("{} (api {api}, schema service replay)", fixture.path);

        let answers = match self.subject.replay_schema_calls(fixture, api, input, calls) {
            SubjectAnswer::Ported(answers) => answers,
            SubjectAnswer::NotPorted => {
                self.count_service_calls(|counts| {
                    counts.not_ported += calls.len();
                    counts.total += calls.len();
                });
                self.refuse_to_bless_not_ported(&at);

                return Ok(());
            }
            SubjectAnswer::InternalError { message } => {
                self.note_internal_error(&at, &message, tally);

                return Ok(());
            }
        };

        if answers.len() != calls.len() {
            let message = format!(
                "{} answers to {} recorded calls",
                answers.len(),
                calls.len()
            );

            self.note_internal_error(&at, &message, tally);

            return Ok(());
        }

        let matched = calls
            .iter()
            .zip(&answers)
            .filter(|(call, answer)| call.answer.as_ref() == answer.as_ref())
            .count();

        self.count_service_calls(|counts| {
            counts.matched += matched;
            counts.total += calls.len();
        });

        let name = schema_calls_file(api);
        let actual_text = indented_json(&replayed_calls_value(calls, answers));

        self.compare_file(
            fixture,
            &name,
            expected_files.get(&name).map(String::as_str),
            Some(&actual_text),
            tally,
        )
    }

    fn count_service_calls(&mut self, count: impl FnOnce(&mut ServiceCalls)) {
        if let Some(counts) = self.verdict.service_calls.as_mut() {
            count(counts);
        }
    }

    /// The expected deltas of each api with expected halves, in run order, keyed by api in file
    /// name order; each delta beside its file name.
    fn expected_deltas_by_api(
        &self,
        fixture: &Fixture,
        expected_files: &ExpectedFiles,
    ) -> Result<IndexMap<String, NamedDeltas>, OracleError> {
        let mut deltas_by_api: IndexMap<String, NamedDeltas> = IndexMap::new();

        for (name, expected_text) in expected_files {
            let Some(OutputFile {
                output: OutputKind::Halves,
                api: Some(api),
                half: Some(half),
            }) = OutputFile::of(name)
            else {
                continue;
            };

            let delta: JsonValue =
                serde_json::from_str(expected_text).map_err(|source| OracleError::Json {
                    path: self.expected_path(fixture, name),
                    source,
                })?;

            deltas_by_api
                .entry(api)
                .or_default()
                .push(name.clone(), ExpectedDelta { half, delta });
        }

        Ok(deltas_by_api)
    }

    fn expected_path(&self, fixture: &Fixture, name: &str) -> camino::Utf8PathBuf {
        expected_directory_of(self.repository_root, fixture).join(name)
    }

    fn compare_file(
        &mut self,
        fixture: &Fixture,
        name: &str,
        expected_text: Option<&str>,
        actual_text: Option<&str>,
        tally: &mut FixtureTally,
    ) -> Result<(), OracleError> {
        let stable_actual_text = actual_text.map(|text| stabilized_text(name, text, None));
        let actual_text = stable_actual_text.as_deref();

        if self.selection.blesses() {
            self.bless_file(fixture, name, actual_text, tally);

            return Ok(());
        }

        let mismatches = self.file_mismatches(fixture, name, expected_text, actual_text)?;

        tally.compared_files += 1;

        if !mismatches.is_empty() {
            tally.failing_files += 1;
        }

        for mismatch in mismatches {
            self.note_failure(fixture, name, &mismatch, (expected_text, actual_text));
        }

        Ok(())
    }

    /// Keeps what the run produced for the expected file `name`: none deletes it.
    fn bless_file(
        &mut self,
        fixture: &Fixture,
        name: &str,
        actual_text: Option<&str>,
        tally: &mut FixtureTally,
    ) {
        let path = self.expected_path(fixture, name);

        self.verdict.blessed.push(match actual_text {
            Some(text) => BlessedFile::written(path, text),
            None => BlessedFile::removed(path),
        });
        tally.compared_files += 1;
    }

    /// Fails a bless run on an output the subject cannot produce yet, so nothing is written.
    fn refuse_to_bless_not_ported(&mut self, at: &str) {
        if self.selection.blesses() {
            self.verdict
                .problems
                .push(format!("cannot bless {at}: it is not ported"));
        }
    }

    /// Fails the run on a subject's internal error, as a problem naming where it happened.
    fn note_internal_error(&mut self, at: &str, message: &str, tally: &mut FixtureTally) {
        self.verdict
            .problems
            .push(format!("internal error in {at}: {message}"));

        tally.compared_files += 1;
        tally.failing_files += 1;
    }

    /// Keeps the first failure of the run, and every failing file with its first mismatch.
    fn note_failure(
        &mut self,
        fixture: &Fixture,
        name: &str,
        mismatch: &Mismatch,
        texts: (Option<&str>, Option<&str>),
    ) {
        let failure = || FirstFailure::new(&fixture.path, name, mismatch, texts);

        self.verdict
            .failing_files
            .note(&fixture.path, name, mismatch.kind, failure);

        if self.verdict.first_failure.is_none() {
            self.verdict.first_failure = Some(failure());
        }
    }

    fn file_mismatches(
        &self,
        fixture: &Fixture,
        name: &str,
        expected_text: Option<&str>,
        actual_text: Option<&str>,
    ) -> Result<Vec<Mismatch>, OracleError> {
        let json_error = |source| OracleError::Json {
            path: self.expected_path(fixture, name),
            source,
        };

        match (expected_text, actual_text) {
            (Some(expected_text), Some(actual_text)) => {
                text_mismatches(expected_text, actual_text).map_err(json_error)
            }
            (Some(expected_text), None) => {
                let expected: Value = serde_json::from_str(expected_text).map_err(json_error)?;

                Ok(vec![only_in_one(
                    String::new(),
                    MismatchKind::Removed,
                    &expected,
                )])
            }
            (None, Some(actual_text)) => Ok(vec![compiled_only(actual_text)]),
            (None, None) => Ok(Vec::new()),
        }
    }
}

/// The diagnostics file beside the delta file `delta_name`, `None` for a name with no `.json`.
fn half_diagnostics_name(delta_name: &str) -> Option<String> {
    delta_name
        .strip_suffix(DELTA_EXTENSION)
        .map(|stem| format!("{stem}{HALF_DIAGNOSTICS_EXTENSION}"))
}

/// The text of a half diagnostics file, none for a half that reported nothing: it has no file.
fn half_report_text(diagnostics: &JsonValue) -> Option<String> {
    let reports_nothing = matches!(diagnostics, JsonValue::Array(entries) if entries.is_empty());

    (!reports_nothing).then(|| indented_json(diagnostics))
}

/// The delta file beside the half diagnostics file `name`, `None` for any other file.
fn delta_name_of(name: &str) -> Option<String> {
    let Some(OutputFile {
        output: OutputKind::HalfDiagnostics,
        ..
    }) = OutputFile::of(name)
    else {
        return None;
    };

    name.strip_suffix(HALF_DIAGNOSTICS_EXTENSION)
        .map(|stem| format!("{stem}{DELTA_EXTENSION}"))
}

/// The schema-calls file the subject's answers give: the recorded calls with their answers
/// replaced, an absent answer omitted.
fn replayed_calls_value(calls: &[RecordedCall], answers: Vec<Option<JsonValue>>) -> JsonValue {
    let entries = calls
        .iter()
        .zip(answers)
        .map(|(call, answer)| {
            let mut entry = JsonObject::new();

            entry.insert("method".to_owned(), JsonValue::String(call.method.clone()));
            entry.insert("args".to_owned(), JsonValue::Array(call.args.clone()));

            if let Some(answer) = answer {
                entry.insert("answer".to_owned(), answer);
            }

            JsonValue::Object(entry)
        })
        .collect();

    JsonValue::Array(entries)
}

/// The mismatch of a file only the compiler wrote.
fn compiled_only(actual_text: &str) -> Mismatch {
    match serde_json::from_str::<Value>(actual_text) {
        Ok(actual) => only_in_one(String::new(), MismatchKind::Added, &actual),
        Err(_) => Mismatch {
            pointer: None,
            kind: MismatchKind::Unparsable,
            expected: None,
            actual: None,
        },
    }
}
