//! `seampact check`: regenerates the run in memory and reports drift from the files on disk.

use camino::Utf8PathBuf;
use seampact_cli_config::{CliIo, print_warnings};
use seampact_generate::{
    DOCUMENT_OWNER, PlanInputs, RunConfigLocation, Stop, find_write_drift, prepare_run,
};
use seampact_target::Registry;
use seampact_writer::HandEditPolicy;

use crate::run_cli::PluginRun;
use crate::unwritten_build_output::UnwrittenBuildOutput;
use crate::{CliError, EXIT_SUCCESS, refuse};

/// The options of `check` beside the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CheckOptions {
    /// The build tool's own directory, whose files are never committed (`--build-directory`).
    pub(crate) build_directory: Option<Utf8PathBuf>,
}

/// Plans the run, generates every entry and document, and compares them with the written files.
///
/// Under the build directory a file that does not exist is no drift, since a fresh checkout has
/// none; one that exists and differs, or is stale, still is.
///
/// # Errors
///
/// [`CliError`] when a file cannot be read, or for a bug.
pub(crate) fn check_command(
    run: &PluginRun,
    registry: &Registry,
    io: &mut dyn CliIo,
    options: &CheckOptions,
) -> Result<i32, CliError> {
    let location = RunConfigLocation {
        file: &run.location.file,
        display_name: &run.location.display_name,
        text_file: run.text_file.as_deref(),
    };
    let inputs = PlanInputs {
        local_bundles: &run.local_bundles,
        installed_modules: run.installed_modules.as_ref(),
    };
    let mut prepared = match prepare_run(&location, io, HandEditPolicy::Refuse, &inputs, registry) {
        Ok(prepared) => prepared,
        Err(Stop::Refused(problems)) => return Ok(refuse(io, problems.as_slice())),
        Err(Stop::Failed(failure)) => return Err(failure.into()),
    };
    let mut unwritten = options
        .build_directory
        .clone()
        .map(UnwrittenBuildOutput::new);

    if let Some(unwritten) = &mut unwritten {
        for write in &mut prepared.entries {
            let output = &write.output;

            unwritten.leave_out_missing(&output.root, &output.entry_id, &mut write.check)?;
        }

        for write in &mut prepared.documents {
            unwritten.leave_out_missing(&write.directory, DOCUMENT_OWNER, &mut write.check)?;
        }
    }

    let drift = find_write_drift(&prepared)?;

    print_warnings(io, &drift.warnings);

    if !drift.errors.is_empty() {
        return Ok(refuse(io, &drift.errors));
    }

    for directory in unwritten.iter().flat_map(UnwrittenBuildOutput::directories) {
        io.stdout(&format!(
            "check: {directory} is under the build directory, and its missing files are not compared.\n"
        ));
    }

    io.stdout("check: the generated files and documents match the committed ones.\n");

    Ok(EXIT_SUCCESS)
}
