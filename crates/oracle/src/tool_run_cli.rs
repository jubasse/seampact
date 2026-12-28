//! The CLI cases of a tool run: the command's transcript, and each call it recorded replayed on a
//! fresh run root.

use camino::{Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;
use seampact_js::cmp_utf16;
use seampact_json::indented_json;
use serde_json::Value;

use crate::compare::{Mismatch, MismatchKind, only_in_one, text_only, value_mismatches};
use crate::expected::files_below;
use crate::native_tree::{native_tree_directory, read_native_tree};
use crate::recorded_calls::{NO_RECORDED_CALLS_FILE, NO_RECORDED_CALLS_TEXT, recorded_steps};
use crate::run_root::{RunRoot, prepared_run_root};
use crate::stabilized::{stabilized_text, stabilized_written_files};
use crate::tool_bless::{
    native_tree_files, recorded_call_text, stable_files_in_order, transcript_text,
};
use crate::tool_compare::{line_mismatches, written_mismatches};
use crate::tool_discovery::{ToolCaseKind, ToolCasePath};
use crate::tool_job::{ToolJob, ToolWork};
use crate::tool_outputs::{CaseOutcome, ComparedOutput, below};
use crate::tool_run::{ToolRun, read_json};
use crate::{
    BlessedFile, CliCase, CliCaseForm, CliCommand, CliStep, ExpectedFilesUse, ExpectedTranscript,
    OracleError, RecordedUnit, SubjectAnswer, Tool, Transcript, read_cli_case,
    read_expected_transcript, read_recorded_tool_file,
};

/// The code of the answer a build gives for a first-party target whose family is not ported yet.
const NOT_BUILT_CODE: &str = "config.target.not-built";

/// The exit code a native case expects of each of its commands: the 1.x runtimes pass their own
/// `generate` and `check`.
const NATIVE_EXIT: i32 = 0;

/// The directory of a command case's transcripts, under its expected directory.
pub(crate) const TRANSCRIPT_DIRECTORY: &str = "cli";

/// The command whose written files a native case compares with the recorded tree.
const GENERATE_COMMAND: &str = "generate";

/// The names a command's streams are stabilised under: they hold no source.
pub(crate) const STDOUT_STREAM: &str = "cli/stdout";
pub(crate) const STDERR_STREAM: &str = "cli/stderr";

impl ToolRun<'_> {
    /// Runs the steps of a CLI case on one root, comparing each command with its transcript or
    /// blessing it; the first command not ported, or failing, ends the case with that outcome.
    pub(crate) fn cli_case(&self, case: &str) -> Result<CaseOutcome, OracleError> {
        let cli_case = read_cli_case(self.repository_root, case)?;
        let root = run_root_of(&cli_case)?;
        let mut compared = Vec::new();
        let mut blessed = Vec::new();
        let mut position = 0;

        for step in &cli_case.steps {
            let CliStep::Command(command) = step else {
                apply_file_step(&cli_case, step, root.path())?;

                continue;
            };

            position += 1;

            match self.command_case(&cli_case, command, position, root.path())? {
                CaseOutcome::Compared(outputs) => compared.extend(outputs),
                CaseOutcome::Blessed(files) => blessed.extend(files),
                other => return Ok(other),
            }
        }

        let unowned_transcripts = self.unowned_transcripts(&cli_case, position)?;

        Ok(match self.expected_files {
            ExpectedFilesUse::Compare => {
                for name in unowned_transcripts {
                    compared.push(self.removed_transcript(&cli_case, name)?);
                }

                CaseOutcome::Compared(compared)
            }
            ExpectedFilesUse::Bless => {
                let directory = self.expected_directory(&cli_case.path);

                blessed.extend(
                    unowned_transcripts
                        .into_iter()
                        .map(|name| BlessedFile::removed(directory.join(name))),
                );

                if records_no_call(&cli_case, &directory)? {
                    blessed.push(BlessedFile::written(
                        directory.join(NO_RECORDED_CALLS_FILE),
                        NO_RECORDED_CALLS_TEXT.to_owned(),
                    ));
                }

                CaseOutcome::Blessed(blessed)
            }
        })
    }

    /// The files under the case's transcript directory that none of its `command_count` commands
    /// writes.
    fn unowned_transcripts(
        &self,
        cli_case: &CliCase,
        command_count: usize,
    ) -> Result<Vec<String>, OracleError> {
        let mut names = Vec::new();

        files_below(
            &self
                .expected_directory(&cli_case.path)
                .join(TRANSCRIPT_DIRECTORY),
            TRANSCRIPT_DIRECTORY,
            &mut names,
        )?;
        names.retain(|name| {
            (1..=command_count).all(|position| *name != cli_case.transcript_file(position))
        });
        names.sort();

        Ok(names)
    }

    /// The comparison of a transcript no command writes: it is only in the expected files.
    fn removed_transcript(
        &self,
        cli_case: &CliCase,
        name: String,
    ) -> Result<ComparedOutput, OracleError> {
        let expected_text = read_text(&self.expected_directory(&cli_case.path).join(&name))?;
        let whole_file = Value::String(expected_text.clone());

        Ok(ComparedOutput {
            name,
            mismatches: vec![only_in_one(
                String::new(),
                MismatchKind::Removed,
                &whole_file,
            )],
            expected_text: Some(expected_text),
            actual_text: None,
        })
    }

    /// Runs the steps before the command at `position` on `root`; `Some` outcome when one of
    /// those commands is not ported or fails.
    fn run_steps_before(
        &self,
        cli_case: &CliCase,
        position: usize,
        root: &Utf8Path,
    ) -> Result<Option<CaseOutcome>, OracleError> {
        let mut commands_run = 0;

        for step in &cli_case.steps {
            let CliStep::Command(command) = step else {
                apply_file_step(cli_case, step, root)?;

                continue;
            };

            commands_run += 1;

            if commands_run >= position {
                break;
            }

            match self.subject.cli(cli_case, command, root) {
                SubjectAnswer::Ported(transcript) if answers_not_built(cli_case, &transcript) => {
                    return Ok(Some(CaseOutcome::NotPorted));
                }
                SubjectAnswer::Ported(_) => {}
                SubjectAnswer::NotPorted => return Ok(Some(CaseOutcome::NotPorted)),
                SubjectAnswer::InternalError { message } => {
                    return Ok(Some(CaseOutcome::InternalError(message)));
                }
            }
        }

        Ok(None)
    }

    fn command_case(
        &self,
        cli_case: &CliCase,
        command: &CliCommand,
        position: usize,
        root: &Utf8Path,
    ) -> Result<CaseOutcome, OracleError> {
        let transcript_file = cli_case.transcript_file(position);
        let transcript_path = self
            .expected_directory(&cli_case.path)
            .join(&transcript_file);

        if self.expected_files == ExpectedFilesUse::Bless {
            return if cli_case.is_native() {
                self.blessed_native_command_case(cli_case, command, transcript_path, root)
            } else {
                Ok(self.blessed_command_case(cli_case, command, transcript_path, root))
            };
        }

        let expected_text = read_text(&transcript_path)?;
        let expected = read_expected_transcript(&transcript_path, &expected_text)?;

        if cli_case.is_native() && !expected.written.is_empty() {
            return Err(OracleError::Shape {
                path: transcript_path,
                problem: "the transcript of a native case holds no written file: they are its \
                          recorded tree"
                    .to_owned(),
            });
        }

        let mut transcript = match self.cli_transcript(cli_case, command, root) {
            Ok(transcript) => transcript,
            Err(outcome) => return Ok(outcome),
        };

        let tree_mismatches = if cli_case.is_native() {
            let written = std::mem::take(&mut transcript.written);

            match self.native_tree_mismatches(cli_case, command, &written, root)? {
                Ok(mismatches) => mismatches,
                Err(problem) => return Ok(CaseOutcome::InternalError(problem)),
            }
        } else {
            Vec::new()
        };

        // The text a bless would write: nothing the recorded one holds can differ unseen.
        let actual_text = match transcript_text(&transcript, root) {
            Ok(text) => text,
            Err(problem) => return Ok(CaseOutcome::InternalError(problem)),
        };

        let mut mismatches = if expected_text == actual_text {
            Vec::new()
        } else {
            naming_the_text(transcript_mismatches(&expected, &transcript, root))
        };

        mismatches.extend(tree_mismatches);

        Ok(CaseOutcome::Compared(vec![ComparedOutput {
            name: transcript_file,
            mismatches,
            expected_text: Some(expected_text),
            actual_text: Some(actual_text),
        }]))
    }

    /// The files a command of a native case wrote against its recorded tree, which only
    /// `generate` writes; the problem when a written manifest does not hash its files.
    fn native_tree_mismatches(
        &self,
        cli_case: &CliCase,
        command: &CliCommand,
        written: &IndexMap<String, Vec<u8>>,
        root: &Utf8Path,
    ) -> Result<Result<Vec<Mismatch>, String>, OracleError> {
        let tree = if is_generate(command) {
            read_native_tree(self.repository_root, &cli_case.path)?
        } else {
            IndexMap::new()
        };

        Ok(stable_files_in_order(written, root).map(|files| {
            let files: IndexMap<String, Vec<u8>> = files.into_iter().collect();

            below("/written", written_mismatches(&tree, &files))
        }))
    }

    fn blessed_command_case(
        &self,
        cli_case: &CliCase,
        command: &CliCommand,
        transcript_path: Utf8PathBuf,
        root: &Utf8Path,
    ) -> CaseOutcome {
        let transcript = match self.cli_transcript(cli_case, command, root) {
            Ok(transcript) => transcript,
            Err(outcome) => return outcome,
        };

        blessed_file_outcome(transcript_path, transcript_text(&transcript, root))
    }

    /// What the subject answered for `command`: its transcript, or the outcome that ends the case
    /// (not ported, not built, or an internal error).
    fn cli_transcript(
        &self,
        cli_case: &CliCase,
        command: &CliCommand,
        root: &Utf8Path,
    ) -> Result<Transcript, CaseOutcome> {
        match self.subject.cli(cli_case, command, root) {
            SubjectAnswer::Ported(transcript) if answers_not_built(cli_case, &transcript) => {
                Err(CaseOutcome::NotPorted)
            }
            SubjectAnswer::Ported(transcript) => Ok(transcript),
            SubjectAnswer::NotPorted => Err(CaseOutcome::NotPorted),
            SubjectAnswer::InternalError { message } => Err(CaseOutcome::InternalError(message)),
        }
    }

    /// A command of a native case is blessed as its transcript without the written files, which
    /// are the recorded tree its `generate` blesses; every command must exit 0, and only
    /// `generate` writes.
    fn blessed_native_command_case(
        &self,
        cli_case: &CliCase,
        command: &CliCommand,
        transcript_path: Utf8PathBuf,
        root: &Utf8Path,
    ) -> Result<CaseOutcome, OracleError> {
        let mut transcript = match self.cli_transcript(cli_case, command, root) {
            Ok(transcript) => transcript,
            Err(outcome) => return Ok(outcome),
        };

        if let Some(problem) = native_bless_problem(command, &transcript) {
            return Ok(CaseOutcome::InternalError(problem));
        }

        let written = std::mem::take(&mut transcript.written);
        let transcript_file = match transcript_text(&transcript, root) {
            Ok(text) => BlessedFile::written(transcript_path, text),
            Err(problem) => return Ok(CaseOutcome::InternalError(problem)),
        };

        if !is_generate(command) {
            return Ok(CaseOutcome::Blessed(vec![transcript_file]));
        }

        let tree_directory = native_tree_directory(self.repository_root, &cli_case.path)?;

        Ok(match native_tree_files(&tree_directory, &written, root) {
            Ok(mut files) => {
                files.push(transcript_file);

                CaseOutcome::Blessed(files)
            }
            Err(problem) => CaseOutcome::InternalError(problem),
        })
    }

    /// One job per recorded call of the unit of `tool` under each selected CLI case.
    pub(crate) fn plan_recorded(
        &self,
        tool: Tool,
        cases: &[ToolCasePath],
    ) -> Result<Vec<ToolJob>, OracleError> {
        let unit = match tool {
            Tool::CliConfig => RecordedUnit::CliConfig,
            Tool::EditorSchemas => RecordedUnit::EditorSchemas,
            Tool::BundleFetch => RecordedUnit::BundleFetch,
            Tool::Openapi
            | Tool::OpenapiMerge
            | Tool::Lint
            | Tool::DiffTable
            | Tool::Diff
            | Tool::Bundle
            | Tool::Cli => return Ok(Vec::new()),
        };
        let mut jobs = Vec::new();

        for case in cases {
            if case.kind != ToolCaseKind::Cli || !self.selects(&case.path) {
                continue;
            }

            // The TypeScript calls of a native case are its refusal of the target, not behaviour to match.
            if read_cli_case(self.repository_root, &case.path)?.is_native() {
                continue;
            }

            let mut names = Vec::new();

            files_below(
                &self.expected_directory(&case.path).join(unit.as_str()),
                unit.as_str(),
                &mut names,
            )?;
            names.sort();

            jobs.extend(names.into_iter().map(|name| {
                ToolJob::new(tool, case.path.as_str(), ToolWork::Recorded { unit, name })
            }));
        }

        Ok(jobs)
    }

    /// Replays the recorded call `name` of the CLI case at `case_path`.
    pub(crate) fn recorded_case_named(
        &self,
        case_path: &str,
        unit: RecordedUnit,
        name: &str,
    ) -> Result<CaseOutcome, OracleError> {
        let cli_case = read_cli_case(self.repository_root, case_path)?;

        self.recorded_case(&cli_case, unit, name)
    }

    fn recorded_case(
        &self,
        cli_case: &CliCase,
        unit: RecordedUnit,
        name: &str,
    ) -> Result<CaseOutcome, OracleError> {
        let path = self.expected_directory(&cli_case.path).join(name);
        let expected_text = read_text(&path)?;
        let recorded = read_recorded_tool_file(&path, &expected_text)?;
        let expected_file: Value = read_json(&path)?;
        let root = run_root_of(cli_case)?;

        if let Some(position) = recorded.step
            && let Some(outcome) = self.run_steps_before(cli_case, position, root.path())?
        {
            return Ok(outcome);
        }

        let answer = match self
            .subject
            .recorded_call(unit, &recorded.call, root.path())
        {
            SubjectAnswer::Ported(answer) => answer,
            SubjectAnswer::NotPorted => return Ok(CaseOutcome::NotPorted),
            SubjectAnswer::InternalError { message } => {
                return Ok(CaseOutcome::InternalError(message));
            }
        };

        let actual_text = stabilized_text(name, &indented_json(&answer.result), Some(root.path()));
        let Ok(actual_result) = serde_json::from_str::<Value>(&actual_text) else {
            return Ok(CaseOutcome::InternalError(format!(
                "the result of {} is no JSON once the run root is replaced",
                recorded.call.function
            )));
        };

        let actual_text = match recorded_call_text(
            &recorded,
            actual_result.clone(),
            &answer.written,
            root.path(),
        ) {
            Ok(text) => text,
            Err(problem) => return Ok(CaseOutcome::InternalError(problem)),
        };

        if self.expected_files == ExpectedFilesUse::Bless {
            return Ok(blessed_file_outcome(path, Ok(actual_text)));
        }

        let Some(expected_result) = expected_file.get("result") else {
            return Err(OracleError::Shape {
                path,
                problem: "a recorded call holds its result".to_owned(),
            });
        };

        let mismatches = if expected_text == actual_text {
            Vec::new()
        } else {
            let written = stabilized_written_files(&answer.written, root.path());

            naming_the_text(
                [
                    below("/result", value_mismatches(expected_result, &actual_result)),
                    below("/written", written_mismatches(&recorded.written, &written)),
                ]
                .concat(),
            )
        };

        Ok(CaseOutcome::Compared(vec![ComparedOutput {
            name: name.to_owned(),
            mismatches,
            expected_text: Some(expected_text),
            actual_text: Some(actual_text),
        }]))
    }
}

/// Whether the case is a one-command case, not native, that records no call.
fn records_no_call(cli_case: &CliCase, directory: &Utf8Path) -> Result<bool, OracleError> {
    let may_say_so = cli_case.form == CliCaseForm::Command && !cli_case.is_native();

    Ok(may_say_so && recorded_steps(directory)?.is_empty())
}

/// The mismatches of each field of a transcript that is not the recorded one.
fn transcript_mismatches(
    expected: &ExpectedTranscript,
    actual: &Transcript,
    root: &Utf8Path,
) -> Vec<Mismatch> {
    let stream = |name: &str, text: &str| stabilized_text(name, text, Some(root));
    let written = stabilized_written_files(&actual.written, root);
    let removed = in_utf16_order(&actual.removed);

    [
        exit_mismatches(expected.exit, actual),
        below(
            "/stdout",
            line_mismatches(&expected.stdout, &stream(STDOUT_STREAM, &actual.stdout)),
        ),
        below(
            "/stderr",
            line_mismatches(&expected.stderr, &stream(STDERR_STREAM, &actual.stderr)),
        ),
        below("/written", written_mismatches(&expected.written, &written)),
        below(
            "/removed",
            value_mismatches(&string_list(&expected.removed), &string_list(&removed)),
        ),
    ]
    .concat()
}

/// The mismatches of two texts that differ: those of their fields, else one of the text itself.
fn naming_the_text(field_mismatches: Vec<Mismatch>) -> Vec<Mismatch> {
    if field_mismatches.is_empty() {
        return vec![text_only()];
    }

    field_mismatches
}

/// The blessed file at `path`, or the reason it cannot be written as an internal error.
fn blessed_file_outcome(path: Utf8PathBuf, text: Result<String, String>) -> CaseOutcome {
    match text {
        Ok(text) => CaseOutcome::Blessed(vec![BlessedFile::written(path, text)]),
        Err(problem) => CaseOutcome::InternalError(problem),
    }
}

fn is_generate(command: &CliCommand) -> bool {
    command.argv.first().map(String::as_str) == Some(GENERATE_COMMAND)
}

/// Why the answer to a command of a native case cannot be blessed.
fn native_bless_problem(command: &CliCommand, transcript: &Transcript) -> Option<String> {
    let command_line = command.argv.join(" ");

    if transcript.exit != NATIVE_EXIT {
        return Some(format!(
            "`{command_line}` exited {}, expected {NATIVE_EXIT}: {}",
            transcript.exit,
            transcript.stderr.trim_end()
        ));
    }

    let wrote = !transcript.written.is_empty();
    let problem = match (is_generate(command), wrote, transcript.removed.is_empty()) {
        (true, false, _) => "wrote no file",
        (true, true, false) => "removed files from a fresh tree",
        (false, true, _) | (false, false, false) => "changed files, only `generate` may",
        (true, true, true) | (false, false, true) => return None,
    };

    Some(format!("`{command_line}` {problem}"))
}

/// Applies a `write` or `remove` step under `root`; a path to remove that is absent, or a file
/// that cannot be written, is a case error.
fn apply_file_step(case: &CliCase, step: &CliStep, root: &Utf8Path) -> Result<(), OracleError> {
    let case_error = |problem: String| OracleError::RunRoot {
        case: case.path.clone(),
        problem,
    };

    match step {
        CliStep::Command(_) => Ok(()),
        CliStep::Write { write } => {
            for (path, text) in write {
                let file = root.join(path);

                if let Some(parent) = file.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|error| case_error(format!("cannot create {parent}: {error}")))?;
                }

                std::fs::write(&file, text)
                    .map_err(|error| case_error(format!("cannot write {file}: {error}")))?;
            }

            Ok(())
        }
        CliStep::Remove { remove } => {
            for path in remove {
                let target = root.join(path);
                let metadata = std::fs::symlink_metadata(&target).map_err(|error| {
                    case_error(format!("the step removes {path}, which is absent: {error}"))
                })?;
                let removed = if metadata.is_dir() {
                    std::fs::remove_dir_all(&target)
                } else {
                    std::fs::remove_file(&target)
                };

                removed.map_err(|error| case_error(format!("cannot remove {target}: {error}")))?;
            }

            Ok(())
        }
    }
}

fn run_root_of(case: &CliCase) -> Result<RunRoot, OracleError> {
    prepared_run_root(case).map_err(|problem| OracleError::RunRoot {
        case: case.path.clone(),
        problem,
    })
}

/// Whether the Rust build answered a family or native case with the refusal of a target it has not
/// built: the case is not ported yet, never a match or a difference.
fn answers_not_built(case: &CliCase, transcript: &Transcript) -> bool {
    case.names_first_party_target()
        && (transcript.stdout.contains(NOT_BUILT_CODE)
            || transcript.stderr.contains(NOT_BUILT_CODE))
}

fn exit_mismatches(expected_exit: i32, transcript: &Transcript) -> Vec<Mismatch> {
    if expected_exit == transcript.exit {
        return Vec::new();
    }

    vec![Mismatch {
        pointer: Some("/exit".to_owned()),
        kind: MismatchKind::Value,
        expected: Some(Value::from(expected_exit)),
        actual: Some(Value::from(transcript.exit)),
    }]
}

fn string_list(paths: &[String]) -> Value {
    Value::Array(paths.iter().cloned().map(Value::String).collect())
}

fn read_text(path: &Utf8Path) -> Result<String, OracleError> {
    std::fs::read_to_string(path).map_err(|source| OracleError::Read {
        path: path.to_owned(),
        source,
    })
}

/// `paths` in UTF-16 code unit order, as the TypeScript harness sorts the removed files.
pub(crate) fn in_utf16_order(paths: &[String]) -> Vec<String> {
    let mut sorted = paths.to_vec();

    sorted.sort_by(|left, right| cmp_utf16(left, right));

    sorted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn family_case(path: &str) -> CliCase {
        CliCase {
            path: path.to_owned(),
            directory: Utf8PathBuf::from("x"),
            steps: Vec::new(),
            form: crate::CliCaseForm::Steps,
            cache_directory: ".cache".to_owned(),
            allow_local: None,
        }
    }

    fn answer_with_stderr(stderr: &str) -> Transcript {
        Transcript {
            exit: 1,
            stdout: String::new(),
            stderr: stderr.to_owned(),
            written: IndexMap::new(),
            removed: Vec::new(),
        }
    }

    #[test]
    fn a_not_built_answer_of_a_family_case_is_not_ported() {
        let answer = answer_with_stderr("error config.target.not-built: the target 'zod'\n");

        assert!(answers_not_built(
            &family_case("cli/family-zod-tasks"),
            &answer
        ));
    }

    #[test]
    fn a_not_built_answer_of_another_case_stays_a_comparison() {
        let answer = answer_with_stderr("error config.target.not-built: the target 'zod'\n");

        assert!(!answers_not_built(
            &family_case("cli/generate-documents-app"),
            &answer
        ));
    }

    #[test]
    fn a_not_built_answer_of_a_native_case_is_not_ported() {
        let answer = answer_with_stderr("error config.target.not-built: the target 'laravel'\n");

        assert!(answers_not_built(
            &family_case("cli/native-laravel-tasks"),
            &answer
        ));
    }

    #[test]
    fn another_answer_of_a_native_case_is_compared() {
        let answer = answer_with_stderr("error config.target.renamed: the target\n");

        assert!(!answers_not_built(
            &family_case("cli/native-laravel-tasks"),
            &answer
        ));
    }

    #[test]
    fn another_answer_of_a_family_case_is_compared() {
        let answer = answer_with_stderr("error config.target.renamed: the target\n");

        assert!(!answers_not_built(
            &family_case("cli/family-zod-tasks"),
            &answer
        ));
    }

    #[test]
    fn removed_paths_sort_by_utf16_unit_not_by_utf8_byte() {
        let paths: Vec<String> = ["a.ts", "\u{ff5a}.ts", "\u{1d49c}.ts"]
            .into_iter()
            .map(str::to_owned)
            .collect();

        assert_eq!(
            in_utf16_order(&paths),
            ["a.ts", "\u{1d49c}.ts", "\u{ff5a}.ts"]
        );
    }
}
