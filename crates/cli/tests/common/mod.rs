// The streams and environment a test runs a command line with, and the trees it copies and reads.

#![allow(dead_code, reason = "each test binary uses part of the shared helpers")]

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;

use camino::{Utf8Path, Utf8PathBuf};
use seampact_cli::{CliError, run_command};
use seampact_cli_config::CliIo;

pub type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The working directory, the environment and the text the command wrote.
pub struct RecordingIo {
    cwd: Utf8PathBuf,
    environment: Vec<(&'static str, &'static str)>,
    pub stdout: String,
    pub stderr: String,
}

impl RecordingIo {
    fn in_directory(cwd: &Utf8Path, environment: &[(&'static str, &'static str)]) -> Self {
        Self {
            cwd: cwd.to_path_buf(),
            environment: environment.to_vec(),
            stdout: String::new(),
            stderr: String::new(),
        }
    }
}

impl CliIo for RecordingIo {
    fn cwd(&self) -> &Utf8Path {
        &self.cwd
    }

    fn stdout(&mut self, text: &str) {
        self.stdout.push_str(text);
    }

    fn stderr(&mut self, text: &str) {
        self.stderr.push_str(text);
    }

    fn environment_variable(&self, name: &str) -> Option<String> {
        self.environment
            .iter()
            .find(|(variable, _)| *variable == name)
            .map(|(_, value)| (*value).to_owned())
    }

    fn today(&self) -> String {
        "2026-01-01".to_owned()
    }
}

/// Runs the command line `words` in `cwd` with no environment variable set.
pub fn run(cwd: &Utf8Path, words: &[&str]) -> Result<(i32, RecordingIo), CliError> {
    run_with_environment(cwd, &[], words)
}

/// Runs the command line `words` in `cwd` with the variables `environment` set.
pub fn run_with_environment(
    cwd: &Utf8Path,
    environment: &[(&'static str, &'static str)],
    words: &[&str],
) -> Result<(i32, RecordingIo), CliError> {
    let command_line: Vec<OsString> = words.iter().map(OsString::from).collect();
    let mut streams = RecordingIo::in_directory(cwd, environment);
    let exit = run_command(&command_line, &mut streams)?;

    Ok((exit, streams))
}

/// A new empty directory, removed with the returned guard.
pub fn empty_directory() -> Result<(tempfile::TempDir, Utf8PathBuf), Box<dyn std::error::Error>> {
    let guard = tempfile::tempdir()?;
    let path = Utf8PathBuf::from_path_buf(guard.path().to_path_buf())
        .map_err(|path| format!("not a UTF-8 path: {}", path.display()))?;

    Ok((guard, path))
}

/// Copies every file below `from` to the same place below `to`.
pub fn copy_directory(from: &Utf8Path, to: &Utf8Path) -> TestResult {
    fs::create_dir_all(to)?;

    for entry in from.read_dir_utf8()? {
        let entry = entry?;
        let target = to.join(entry.file_name());

        if entry.file_type()?.is_dir() {
            copy_directory(entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }

    Ok(())
}

/// The bytes of every file below `directory`, keyed by its path below `base`; none for a directory
/// that does not exist.
pub fn read_file_bytes(
    base: &Utf8Path,
    directory: &Utf8Path,
    files: &mut BTreeMap<String, Vec<u8>>,
) -> TestResult {
    if !directory.exists() {
        return Ok(());
    }

    for entry in directory.read_dir_utf8()? {
        let entry = entry?;

        if entry.file_type()?.is_dir() {
            read_file_bytes(base, entry.path(), files)?;
        } else {
            files.insert(
                entry.path().strip_prefix(base)?.to_string(),
                fs::read(entry.path())?,
            );
        }
    }

    Ok(())
}
