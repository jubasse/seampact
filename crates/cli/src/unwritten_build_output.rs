//! What `check --build-directory` leaves out: a file under the build directory that does not exist
//! is no drift, since a fresh checkout has none there.

use camino::{Utf8Path, Utf8PathBuf};
use seampact_generate::GenerateError;
use seampact_paths::{is_inside_or_equal, lstat_if_present};
use seampact_target::{GeneratedFile, Refused};
use seampact_writer::{HandEditPolicy, PlannedWrite, WriteStop, plan_generated_write};

use crate::CliError;

/// The outputs under the build directory with files that do not exist yet.
#[derive(Debug)]
pub(crate) struct UnwrittenBuildOutput {
    build_directory: Utf8PathBuf,
    directories: Vec<Utf8PathBuf>,
}

impl UnwrittenBuildOutput {
    pub(crate) const fn new(build_directory: Utf8PathBuf) -> Self {
        Self {
            build_directory,
            directories: Vec::new(),
        }
    }

    /// The output directories whose missing files [`Self::leave_out_missing`] left out.
    pub(crate) fn directories(&self) -> &[Utf8PathBuf] {
        &self.directories
    }

    /// Plans `check`, the write of `owner` into `directory`, again without its files that do not
    /// exist when `directory` is under the build directory; a refused write stays as it is.
    ///
    /// # Errors
    ///
    /// [`CliError`] when a file cannot be read.
    pub(crate) fn leave_out_missing(
        &mut self,
        directory: &Utf8Path,
        owner: &str,
        check: &mut Result<PlannedWrite, Refused>,
    ) -> Result<(), CliError> {
        let Ok(write) = check.as_ref() else {
            return Ok(());
        };

        if !is_inside_or_equal(&self.build_directory, directory) {
            return Ok(());
        }

        let existing = existing_files(write)?;

        if existing.len() == write.files().count() {
            return Ok(());
        }

        *check = match plan_generated_write(directory, owner, existing, HandEditPolicy::Refuse) {
            Ok(write) => Ok(write),
            Err(WriteStop::Refused(refused)) => Err(refused),
            Err(WriteStop::Failed(error)) => return Err(GenerateError::from(error).into()),
        };
        self.directories.push(directory.to_owned());

        Ok(())
    }
}

/// The files of the write whose path exists.
fn existing_files(write: &PlannedWrite) -> Result<Vec<GeneratedFile>, CliError> {
    let mut existing = Vec::new();

    for (path, bytes) in write.files() {
        let file = write.root_directory().join(path);
        let metadata = lstat_if_present(&file).map_err(|error| CliError::io(&file, &error))?;

        if metadata.is_some() {
            existing.push(GeneratedFile {
                path: path.to_owned(),
                contents: String::from_utf8_lossy(bytes).into_owned(),
            });
        }
    }

    Ok(existing)
}
