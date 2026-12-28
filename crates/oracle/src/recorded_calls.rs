//! The calls a command case recorded, held against its commands, so that a lost call set is
//! seen.

use std::collections::BTreeSet;

use camino::Utf8Path;

use crate::expected::files_below;
use crate::fixtures::read_text;
use crate::tool_discovery::{ToolCaseKind, ToolCasePath};
use crate::tool_run::ToolRun;
use crate::tool_run_cli::TRANSCRIPT_DIRECTORY;
use crate::{
    CliCase, CliCaseForm, CliStep, ExpectedFilesUse, OracleError, RecordedUnit, read_cli_case,
    read_recorded_tool_file,
};

/// The file by which a one-command case says it records no call.
pub(crate) const NO_RECORDED_CALLS_FILE: &str = "recorded-calls.json";

/// What that file holds: no call.
pub(crate) const NO_RECORDED_CALLS_TEXT: &str = "[]\n";

impl ToolRun<'_> {
    /// Fails on a selected command case whose recorded calls do not match its commands: the
    /// subject records none, so a case would be compared or blessed without them in silence.
    ///
    /// A native case records no call. A bless accepts a one-command case with neither calls nor
    /// the file saying so once its transcript is recorded, and writes that file.
    pub(crate) fn check_recorded_calls(&self, cases: &[ToolCasePath]) -> Result<(), OracleError> {
        for case in cases {
            if case.kind != ToolCaseKind::Cli || !self.selects(&case.path) {
                continue;
            }

            self.check_case_calls(&read_cli_case(self.repository_root, &case.path)?)?;
        }

        Ok(())
    }

    fn check_case_calls(&self, cli_case: &CliCase) -> Result<(), OracleError> {
        let directory = self.expected_directory(&cli_case.path);
        let marker = directory.join(NO_RECORDED_CALLS_FILE);
        let recorded_steps = recorded_steps(&directory)?;

        if marker.exists() {
            let records_calls = !recorded_steps.is_empty()
                || cli_case.is_native()
                || cli_case.form == CliCaseForm::Steps;

            if records_calls {
                return Err(OracleError::Shape {
                    path: marker,
                    problem: "only a one-command case that records no call holds this file: \
                              delete it"
                        .to_owned(),
                });
            }

            if read_text(&marker)? != NO_RECORDED_CALLS_TEXT {
                return Err(OracleError::Shape {
                    path: marker,
                    problem: "the file of a case that records no call holds `[]`".to_owned(),
                });
            }

            return Ok(());
        }

        if cli_case.is_native() {
            return Ok(());
        }

        let covered = match cli_case.form {
            CliCaseForm::Command if recorded_steps.is_empty() => {
                self.expected_files == ExpectedFilesUse::Bless
                    && directory.join(TRANSCRIPT_DIRECTORY).exists()
            }
            CliCaseForm::Command => recorded_steps == BTreeSet::from([None]),
            CliCaseForm::Steps => {
                let command_count = cli_case
                    .steps
                    .iter()
                    .filter(|step| matches!(step, CliStep::Command(_)))
                    .count();

                recorded_steps == (1..=command_count).map(Some).collect()
            }
        };

        if covered {
            return Ok(());
        }

        Err(OracleError::Shape {
            path: directory,
            problem: "the recorded calls do not cover the commands one for one, and they cannot \
                      be planned, the CLI records none: commit them as \
                      <unit>/<NN>-<function>.json, each with the `step` of its command (no `step` \
                      in a one-command case). A one-command case that records none holds `[]` in \
                      recorded-calls.json, which a bless writes once `{}` stands as its \
                      transcript under cli/"
                .to_owned(),
        })
    }
}

/// The `step` of each call recorded under the case's expected `directory`, whatever its unit.
pub(crate) fn recorded_steps(directory: &Utf8Path) -> Result<BTreeSet<Option<usize>>, OracleError> {
    let mut steps = BTreeSet::new();

    for unit in [
        RecordedUnit::CliConfig,
        RecordedUnit::EditorSchemas,
        RecordedUnit::BundleFetch,
    ] {
        let mut names = Vec::new();

        files_below(&directory.join(unit.as_str()), unit.as_str(), &mut names)?;

        for name in names {
            let path = directory.join(name);

            steps.insert(read_recorded_tool_file(&path, &read_text(&path)?)?.step);
        }
    }

    Ok(steps)
}
