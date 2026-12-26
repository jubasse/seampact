//! Where an app is built: the directory `--dir` names, or a temporary one.

use std::fs;
use std::io::ErrorKind;

use anyhow::Context;
use camino::{Utf8Path, Utf8PathBuf};

/// The start of the name of a temporary work directory.
const TEMPORARY_PREFIX: &str = "seampact-ci-app";

/// The work directory of one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkDirectory {
    /// Named by the caller, and kept.
    Given(Utf8PathBuf),
    /// Made for this run, and removed once the app passes.
    Temporary(Utf8PathBuf),
}

impl WorkDirectory {
    /// Creates the directory of the app `name`, `given` or temporary; the scripts refuse to build
    /// over an earlier app, so it must be new or empty.
    pub fn create(name: &str, given: Option<&str>) -> anyhow::Result<Self> {
        let directory = if let Some(given) = given {
            Self::Given(absolute_path(given)?)
        } else {
            Self::Temporary(temporary_path(name)?)
        };

        create_empty_directory(directory.path())?;

        Ok(directory)
    }

    /// The absolute path of the directory.
    pub fn path(&self) -> &Utf8Path {
        match self {
            Self::Given(path) | Self::Temporary(path) => path,
        }
    }

    /// Removes a temporary directory, for an app that passed.
    pub fn discard(self) -> anyhow::Result<()> {
        match self {
            Self::Given(_) => Ok(()),
            Self::Temporary(path) => {
                fs::remove_dir_all(&path).with_context(|| format!("cannot remove {path}"))
            }
        }
    }
}

/// `path` against the current directory.
pub fn absolute_path(path: &str) -> anyhow::Result<Utf8PathBuf> {
    let absolute =
        std::path::absolute(path).with_context(|| format!("cannot make `{path}` absolute"))?;

    Utf8PathBuf::from_path_buf(absolute)
        .map_err(|path| anyhow::anyhow!("{} is not a UTF-8 path", path.display()))
}

/// The temporary directory of the app `name`, one a process.
fn temporary_path(name: &str) -> anyhow::Result<Utf8PathBuf> {
    let file_name = format!("{TEMPORARY_PREFIX}-{name}-{}", std::process::id());
    let temporary = Utf8PathBuf::from_path_buf(std::env::temp_dir())
        .map_err(|path| anyhow::anyhow!("{} is not UTF-8", path.display()))?;

    Ok(temporary.join(file_name))
}

fn create_empty_directory(directory: &Utf8Path) -> anyhow::Result<()> {
    match fs::read_dir(directory) {
        Ok(mut entries) => {
            if entries.next().is_some() {
                anyhow::bail!("{directory} is not empty: give a new work directory");
            }

            Ok(())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::create_dir_all(directory).with_context(|| format!("cannot create {directory}"))
        }
        Err(error) => Err(error).with_context(|| format!("cannot read {directory}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_given_directory_with_something_in_it_is_refused_and_kept() {
        let scratch = scratch_directory("given");

        fs::write(scratch.join("earlier"), "").unwrap();

        let refusal = WorkDirectory::create("node", Some(scratch.as_str()))
            .err()
            .map(|error| error.to_string());
        let kept = scratch.join("earlier").is_file();

        fs::remove_dir_all(&scratch).unwrap();

        assert!(refusal.is_some_and(|problem| problem.contains("not empty")));
        assert!(kept);
    }

    #[test]
    fn only_a_temporary_directory_is_removed_once_the_app_passes() {
        let scratch = scratch_directory("kept");
        let given = WorkDirectory::create("node", Some(scratch.as_str())).unwrap();
        let temporary = WorkDirectory::create("node", None).unwrap();
        let temporary_path = temporary.path().to_owned();

        given.discard().unwrap();
        temporary.discard().unwrap();

        let given_kept = scratch.is_dir();

        fs::remove_dir_all(&scratch).unwrap();

        assert!(given_kept);
        assert!(!temporary_path.exists(), "{temporary_path}");
    }

    /// A new directory of this test run; `tempfile` is not part of the light build.
    fn scratch_directory(name: &str) -> Utf8PathBuf {
        let directory = Utf8PathBuf::from_path_buf(std::env::temp_dir())
            .unwrap()
            .join(format!(
                "xtask-work-directory-{name}-{}",
                std::process::id()
            ));

        fs::create_dir_all(&directory).unwrap();

        directory
    }
}
