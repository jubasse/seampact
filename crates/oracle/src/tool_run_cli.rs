//! The CLI cases of a tool run: the command's transcript, and each call it recorded replayed on a
//! fresh run root.

use camino::{Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;
use seampact_js::cmp_utf16;
use seampact_json::indented_json;
use serde_json::Value;

use crate::compare::{Mismatch, MismatchKind, value_mismatches};
use crate::expected::files_below;
use crate::generated_compare::{
    DOCUMENT_OWNER, GENERATED_MANIFEST_FILE, generated_file_mismatch, generated_file_pointer,
    holding_directory, is_token_compared, manifest_directory, manifest_v2_mismatches,
};
use crate::native_tree::{native_tree_directory, read_native_tree};
use crate::run_root::{RunRoot, prepared_run_root};
use crate::stabilized::{stabilized_files, stabilized_text, stabilized_written_files};
use crate::tool_bless::{native_tree_files, recorded_call_text, transcript_text};
use crate::tool_compare::{line_mismatches, unparsable, written_mismatches};
use crate::tool_discovery::{ToolCaseKind, ToolCasePath};
use crate::tool_job::{ToolJob, ToolWork};
use crate::tool_outputs::{CaseOutcome, ComparedOutput, below, output_file};
use crate::tool_run::{ToolRun, read_json};
use crate::tool_subject::{with_short_ids, with_short_ids_in_value};
use crate::{
    BlessedFile, CliCase, CliCommand, CliStep, ExpectedFilesUse, ExpectedWrittenFile, OracleError,
    OutputKind, RecordedUnit, SubjectAnswer, Tool, Transcript, read_cli_case,
    read_expected_transcript, read_recorded_tool_file,
};

/// The recorded function whose result holds a bundle manifest.
const FETCH_BUNDLE_FUNCTION: &str = "fetchBundle";

/// The code of the answer a build gives for a first-party target whose family is not ported yet.
const NOT_BUILT_CODE: &str = "config.target.not-built";

/// The exit code a native case expects of each of its commands: the 1.x runtimes pass their own
/// `generate` and `check`.
const NATIVE_EXIT: i32 = 0;

/// The directory of a command case's transcripts, under its expected directory.
const TRANSCRIPT_DIRECTORY: &str = "cli";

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

        Ok(match self.expected_files {
            ExpectedFilesUse::Compare => CaseOutcome::Compared(compared),
            ExpectedFilesUse::Bless => CaseOutcome::Blessed(blessed),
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
        if cli_case.is_native() {
            return self.native_command_case(cli_case, command, position, root);
        }

        let transcript_file = cli_case.transcript_file(position);
        let transcript_path = self
            .expected_directory(&cli_case.path)
            .join(&transcript_file);

        if self.expected_files == ExpectedFilesUse::Bless {
            return Ok(self.blessed_command_case(cli_case, command, transcript_path, root));
        }

        let expected_text = read_text(&transcript_path)?;
        let expected = read_expected_transcript(&transcript_path, &expected_text)?;

        let transcript = match self.cli_transcript(cli_case, command, root) {
            Ok(transcript) => transcript,
            Err(outcome) => return Ok(outcome),
        };

        let packages = self.subject.first_party_packages();
        let stdout = short_ids_of_family_case(
            cli_case,
            &stabilized_text(STDOUT_STREAM, &transcript.stdout, Some(root)),
            &packages,
        );
        let stderr = short_ids_of_family_case(
            cli_case,
            &stabilized_text(STDERR_STREAM, &transcript.stderr, Some(root)),
            &packages,
        );
        let expected_stdout = short_ids_of_family_case(cli_case, &expected.stdout, &packages);
        let expected_stderr = short_ids_of_family_case(cli_case, &expected.stderr, &packages);
        let removed = in_utf16_order(&transcript.removed);

        let short_id_of = |package_name: &str| self.subject.target_short_id(package_name);
        let written = stabilized_files(&transcript.written, Some(root));
        let split = split_generated(&expected.written, &written, root, &short_id_of)?;

        let fields = [
            (
                OutputKind::CliExit,
                exit_mismatches(expected.exit, &transcript),
            ),
            (
                OutputKind::CliStdout,
                below("/stdout", line_mismatches(&expected_stdout, &stdout)),
            ),
            (
                OutputKind::CliStderr,
                below("/stderr", line_mismatches(&expected_stderr, &stderr)),
            ),
            (
                OutputKind::CliFiles,
                [
                    below(
                        "/written",
                        written_mismatches(&split.expected_rest, &split.actual_rest),
                    ),
                    below("/written", split.manifest_mismatches),
                    below(
                        "/removed",
                        value_mismatches(&string_list(&expected.removed), &string_list(&removed)),
                    ),
                ]
                .concat(),
            ),
            (OutputKind::Generated, split.generated_mismatches),
        ];

        Ok(CaseOutcome::Compared(compared_fields(
            &transcript_file,
            fields,
            Some(&expected_text),
        )))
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

    /// A command of a native case. The TypeScript CLI refuses a native target, so there is no
    /// transcript to compare: the exit code must be 0, and the files a `generate` writes are the
    /// recorded tree of the 1.x runtime, compared as generated output; no other command writes.
    fn native_command_case(
        &self,
        cli_case: &CliCase,
        command: &CliCommand,
        position: usize,
        root: &Utf8Path,
    ) -> Result<CaseOutcome, OracleError> {
        if self.expected_files == ExpectedFilesUse::Bless {
            return self.blessed_native_command_case(cli_case, command, root);
        }

        let transcript = match self.cli_transcript(cli_case, command, root) {
            Ok(transcript) => transcript,
            Err(outcome) => return Ok(outcome),
        };
        let recorded_tree = if is_generate(command) {
            read_native_tree(self.repository_root, &cli_case.path)?
        } else {
            IndexMap::new()
        };
        let short_id_of = |package_name: &str| self.subject.target_short_id(package_name);
        let written = stabilized_files(&transcript.written, Some(root));
        let split = split_generated(&recorded_tree, &written, root, &short_id_of)?;
        let fields = [
            (
                OutputKind::CliExit,
                exit_mismatches(NATIVE_EXIT, &transcript),
            ),
            (
                OutputKind::CliFiles,
                [
                    below(
                        "/written",
                        written_mismatches(&split.expected_rest, &split.actual_rest),
                    ),
                    below("/written", split.manifest_mismatches),
                ]
                .concat(),
            ),
            (OutputKind::Generated, split.generated_mismatches),
        ];

        Ok(CaseOutcome::Compared(compared_fields(
            &cli_case.transcript_file(position),
            fields,
            None,
        )))
    }

    /// The tree of a native case is blessed from its `generate`; its other commands hold nothing,
    /// so each must still exit 0 and write no file.
    fn blessed_native_command_case(
        &self,
        cli_case: &CliCase,
        command: &CliCommand,
        root: &Utf8Path,
    ) -> Result<CaseOutcome, OracleError> {
        let transcript = match self.cli_transcript(cli_case, command, root) {
            Ok(transcript) => transcript,
            Err(outcome) => return Ok(outcome),
        };

        if let Some(problem) = native_bless_problem(command, &transcript) {
            return Ok(CaseOutcome::InternalError(problem));
        }

        if !is_generate(command) {
            return Ok(CaseOutcome::Blessed(Vec::new()));
        }

        let tree_directory = native_tree_directory(self.repository_root, &cli_case.path)?;

        Ok(
            match native_tree_files(&tree_directory, &transcript.written, root) {
                Ok(files) => CaseOutcome::Blessed(files),
                Err(problem) => CaseOutcome::InternalError(problem),
            },
        )
    }

    /// Fails a bless on a command case never blessed and holding no recorded call: the subject
    /// records none, so the case would be blessed without them in silence.
    pub(crate) fn refuse_unplanned_recorded_calls(
        &self,
        cases: &[ToolCasePath],
    ) -> Result<(), OracleError> {
        if self.expected_files != ExpectedFilesUse::Bless {
            return Ok(());
        }

        for case in cases {
            if case.kind != ToolCaseKind::Cli || !self.selects(&case.path) {
                continue;
            }

            let directory = self.expected_directory(&case.path);
            let holds_expected_files = [
                TRANSCRIPT_DIRECTORY,
                RecordedUnit::CliConfig.as_str(),
                RecordedUnit::EditorSchemas.as_str(),
                RecordedUnit::BundleFetch.as_str(),
            ]
            .iter()
            .any(|entry| directory.join(entry).exists());

            if holds_expected_files || read_cli_case(self.repository_root, &case.path)?.is_native()
            {
                continue;
            }

            return Err(OracleError::Shape {
                path: directory,
                problem: "a new command case: its recorded calls cannot be planned, the CLI \
                          records none. Commit the calls it records as \
                          <unit>/<NN>-<function>.json, or `{}` as its transcript under cli/ when \
                          it records none, then bless again"
                    .to_owned(),
            });
        }

        Ok(())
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

        if self.expected_files == ExpectedFilesUse::Bless {
            let text = recorded_call_text(&recorded, actual_result, &answer.written, root.path());

            return Ok(blessed_file_outcome(path, text));
        }

        let written = stabilized_written_files(&answer.written, root.path());
        let is_fetch = recorded.call.function == FETCH_BUNDLE_FUNCTION;
        let Some(expected_result) = expected_file.get("result").cloned() else {
            return Err(OracleError::Shape {
                path,
                problem: "a recorded call holds its result".to_owned(),
            });
        };
        // The fixtures' configs name the short ids, the recorded results may name the 1.x packages.
        let packages = self.subject.first_party_packages();
        let expected_result = without_manifest_compiler(
            with_short_ids_in_value(&expected_result, &packages),
            is_fetch,
        );
        let actual_result =
            without_manifest_compiler(with_short_ids_in_value(&actual_result, &packages), is_fetch);
        let mismatches = [
            below(
                "/result",
                value_mismatches(&expected_result, &actual_result),
            ),
            below("/written", written_mismatches(&recorded.written, &written)),
        ]
        .concat();

        Ok(CaseOutcome::Compared(vec![ComparedOutput {
            name: name.to_owned(),
            file: output_file(unit_output(unit)),
            mismatches,
            expected_text: Some(expected_text),
            actual_text: Some(actual_text),
        }]))
    }
}

/// One compared output per field, all named after the transcript file of the step.
fn compared_fields<const FIELDS: usize>(
    transcript_file: &str,
    fields: [(OutputKind, Vec<Mismatch>); FIELDS],
    expected_text: Option<&str>,
) -> Vec<ComparedOutput> {
    fields
        .into_iter()
        .map(|(output, mismatches)| ComparedOutput {
            name: transcript_file.to_owned(),
            file: output_file(output),
            mismatches,
            expected_text: expected_text.map(str::to_owned),
            actual_text: None,
        })
        .collect()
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

const fn unit_output(unit: RecordedUnit) -> OutputKind {
    match unit {
        RecordedUnit::CliConfig => OutputKind::CliConfig,
        RecordedUnit::EditorSchemas => OutputKind::EditorSchemas,
        RecordedUnit::BundleFetch => OutputKind::BundleFetch,
    }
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

/// The written files of one command split by how they compare: generated files as token streams,
/// manifests by their hashes, and the rest (documents of an `openapi` directory included) as every
/// written file.
struct GeneratedSplit {
    generated_mismatches: Vec<Mismatch>,
    manifest_mismatches: Vec<Mismatch>,
    expected_rest: IndexMap<String, ExpectedWrittenFile>,
    actual_rest: IndexMap<String, Vec<u8>>,
}

fn split_generated(
    expected: &IndexMap<String, ExpectedWrittenFile>,
    actual: &IndexMap<String, Vec<u8>>,
    root: &Utf8Path,
    short_id_of: &dyn Fn(&str) -> Option<String>,
) -> Result<GeneratedSplit, OracleError> {
    let on_disk = manifest_directories_on_disk(root)?;
    let mut directories: Vec<&str> = expected
        .keys()
        .chain(actual.keys())
        .filter_map(|path| manifest_directory(path))
        .chain(on_disk.iter().map(String::as_str))
        .collect();

    directories.sort_unstable();
    directories.dedup();

    let mut split = GeneratedSplit {
        generated_mismatches: Vec::new(),
        manifest_mismatches: Vec::new(),
        expected_rest: IndexMap::new(),
        actual_rest: IndexMap::new(),
    };
    let mut paths: Vec<&String> = expected.keys().chain(actual.keys()).collect();

    paths.sort_unstable();
    paths.dedup();

    for path in paths {
        let expected_file = expected.get(path);
        let actual_bytes = actual.get(path);
        let directory = holding_directory(path, &directories);
        let is_document_directory = directory.is_some_and(|directory| {
            manifest_owner(expected, actual, root, directory).as_deref() == Some(DOCUMENT_OWNER)
        });

        if let Some(directory) = manifest_directory(path) {
            split.manifest_mismatches.extend(manifest_file_mismatches(
                path,
                expected_file,
                actual_bytes,
                &root.join(directory),
                &|relative| expected_bytes_below(expected, directory, relative),
            ));

            continue;
        }

        if directory.is_none() || is_document_directory || !is_token_compared(path) {
            if let Some(expected_file) = expected_file {
                split
                    .expected_rest
                    .insert(path.clone(), expected_file.clone());
            }

            if let Some(actual_bytes) = actual_bytes {
                split.actual_rest.insert(path.clone(), actual_bytes.clone());
            }

            continue;
        }

        split.generated_mismatches.extend(generated_mismatch(
            path,
            expected_file,
            actual_bytes,
            short_id_of,
        ));
    }

    Ok(split)
}

/// The directories of the manifests under `root` once the step ran, so a file rewritten without
/// its manifest still belongs to its generated directory.
fn manifest_directories_on_disk(root: &Utf8Path) -> Result<Vec<String>, OracleError> {
    let mut names = Vec::new();

    files_below(root, "", &mut names)?;

    Ok(names
        .iter()
        .filter_map(|name| manifest_directory(name.trim_start_matches('/')))
        .map(str::to_owned)
        .collect())
}

/// The one mismatch of a generated file: present on one side only, not text, or its tokens.
fn generated_mismatch(
    path: &str,
    expected_file: Option<&ExpectedWrittenFile>,
    actual_bytes: Option<&Vec<u8>>,
    short_id_of: &dyn Fn(&str) -> Option<String>,
) -> Option<Mismatch> {
    let pointer = generated_file_pointer(path);

    let (Some(expected_file), Some(actual_bytes)) = (expected_file, actual_bytes) else {
        let kind = if expected_file.is_some() {
            MismatchKind::Removed
        } else {
            MismatchKind::Added
        };

        return Some(file_only_on_one_side(pointer, kind));
    };

    let (Some(expected_text), Ok(actual_text)) = (
        expected_file.text.as_deref(),
        std::str::from_utf8(actual_bytes),
    ) else {
        return Some(Mismatch {
            pointer: Some(pointer),
            ..unparsable()
        });
    };

    generated_file_mismatch(path, expected_text, actual_text, short_id_of)
}

/// The mismatches of a manifest written by one side or both.
fn manifest_file_mismatches(
    path: &str,
    expected_file: Option<&ExpectedWrittenFile>,
    actual_bytes: Option<&Vec<u8>>,
    directory: &Utf8Path,
    expected_bytes_of: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Vec<Mismatch> {
    let pointer = generated_file_pointer(path);

    let (Some(expected_file), Some(actual_bytes)) = (expected_file, actual_bytes) else {
        let kind = if expected_file.is_some() {
            MismatchKind::Removed
        } else {
            MismatchKind::Added
        };

        return vec![file_only_on_one_side(pointer, kind)];
    };

    let (Some(expected_text), Ok(actual_text)) = (
        expected_file.text.as_deref(),
        std::str::from_utf8(actual_bytes),
    ) else {
        return vec![Mismatch {
            pointer: Some(pointer),
            ..unparsable()
        }];
    };

    manifest_v2_mismatches(
        path,
        expected_text,
        actual_text,
        directory,
        expected_bytes_of,
    )
}

fn file_only_on_one_side(pointer: String, kind: MismatchKind) -> Mismatch {
    Mismatch {
        pointer: Some(pointer),
        kind,
        expected: None,
        actual: None,
    }
}

/// The owner a written manifest of `directory` names, the TypeScript one first.
fn manifest_owner(
    expected: &IndexMap<String, ExpectedWrittenFile>,
    actual: &IndexMap<String, Vec<u8>>,
    root: &Utf8Path,
    directory: &str,
) -> Option<String> {
    let manifest_path = path_below(directory, GENERATED_MANIFEST_FILE);
    let expected_text = expected
        .get(&manifest_path)
        .and_then(|file| file.text.clone());
    let actual_text = actual
        .get(&manifest_path)
        .and_then(|bytes| String::from_utf8(bytes.clone()).ok());

    let disk_text = std::fs::read_to_string(root.join(&manifest_path)).ok();

    [expected_text, actual_text, disk_text]
        .into_iter()
        .flatten()
        .find_map(|text| {
            let manifest: Value = serde_json::from_str(&text).ok()?;

            manifest.get("owner")?.as_str().map(str::to_owned)
        })
}

fn expected_bytes_below(
    expected: &IndexMap<String, ExpectedWrittenFile>,
    directory: &str,
    relative: &str,
) -> Option<Vec<u8>> {
    expected
        .get(&path_below(directory, relative))
        .and_then(|file| file.text.clone())
        .map(String::into_bytes)
}

fn path_below(directory: &str, relative: &str) -> String {
    if directory.is_empty() {
        relative.to_owned()
    } else {
        format!("{directory}/{relative}")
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

/// The fetch result with `/manifest/compiler` set to `null`, as a bundle manifest is compared: the
/// TypeScript and the Rust builds name different compilers.
fn without_manifest_compiler(mut result: Value, is_fetch: bool) -> Value {
    if !is_fetch {
        return result;
    }

    if let Some(Value::Object(manifest)) = result.get_mut("manifest")
        && manifest.contains_key("compiler")
    {
        manifest.insert("compiler".to_owned(), Value::Null);
    }

    result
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

/// `text` with the first-party package names as short ids when `cli_case` runs a family, whose
/// 1.x package the TypeScript side names; any other case keeps both sides as written.
fn short_ids_of_family_case(
    cli_case: &CliCase,
    text: &str,
    packages: &[(String, String)],
) -> String {
    if cli_case.is_family() {
        return with_short_ids(text, packages);
    }

    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fetch_result_compares_its_manifest_without_the_compiler() {
        let result = serde_json::json!({ "ok": true, "manifest": { "compiler": { "name": "x" }, "apis": [] } });

        let normalized = without_manifest_compiler(result.clone(), true);

        assert_eq!(normalized["manifest"]["compiler"], Value::Null);
        assert_eq!(without_manifest_compiler(result.clone(), false), result);
    }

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

    #[test]
    fn a_family_case_compares_package_names_as_short_ids_and_another_case_as_written() {
        let packages = [("@seampact/codegen-ts".to_owned(), "ts".to_owned())];
        let text = "linked @seampact/codegen-ts\n";

        assert_eq!(
            short_ids_of_family_case(&family_case("cli/family-ts-tasks"), text, &packages),
            "linked ts\n"
        );
        assert_eq!(
            short_ids_of_family_case(&family_case("cli/generate-documents-app"), text, &packages),
            text
        );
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
    fn a_file_rewritten_without_its_manifest_still_compares_as_generated()
    -> Result<(), Box<dyn std::error::Error>> {
        let temporary = tempfile::tempdir()?;
        let root =
            Utf8Path::from_path(temporary.path()).ok_or("the temporary directory is not UTF-8")?;

        std::fs::create_dir_all(root.join("out"))?;
        std::fs::write(
            root.join("out").join(GENERATED_MANIFEST_FILE),
            r#"{"owner":"probe-server","files":[]}"#,
        )?;

        let expected_text = "// Generated by probe-server 1.0.0 from api \"tasks\". Do not edit.\nexport const a = 1;\n";
        let actual_text = "// Generated by seampact 2.0.0 (probe-server) from api \"tasks\". Do not edit.\nexport const a = 1;\n";
        let expected: IndexMap<String, ExpectedWrittenFile> = [(
            "out/a.ts".to_owned(),
            ExpectedWrittenFile {
                sha256: String::new(),
                text: Some(expected_text.to_owned()),
                ustar: None,
            },
        )]
        .into_iter()
        .collect();
        let actual: IndexMap<String, Vec<u8>> =
            [("out/a.ts".to_owned(), actual_text.as_bytes().to_vec())]
                .into_iter()
                .collect();

        let split = split_generated(&expected, &actual, root, &|name| {
            (name == "probe-server").then(|| "probe-server".to_owned())
        })?;

        assert_eq!(split.generated_mismatches, []);
        assert!(split.expected_rest.is_empty());

        Ok(())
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
