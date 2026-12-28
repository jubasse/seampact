//! What every app build shares: the repository, the binary and the work directory, and how a step
//! runs.

use std::ffi::OsStr;
use std::process::Command;
use std::time::Instant;

use anyhow::Context;
use camino::{Utf8Path, Utf8PathBuf};

/// The variable the consumer scripts and suites name the `seampact` binary with.
const BINARY_VARIABLE: &str = "SEAMPACT_BIN";

/// One `ci app` run; every path is absolute, since the steps run from different directories.
#[derive(Debug, Clone)]
pub struct AppRun<'run> {
    pub repository: &'run Utf8Path,
    pub binary: Utf8PathBuf,
    pub work: Utf8PathBuf,
}

impl AppRun<'_> {
    /// `program`, run from the repository root with [`BINARY_VARIABLE`] set.
    pub fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);

        command
            .current_dir(self.repository)
            .env(BINARY_VARIABLE, &self.binary);

        command
    }

    /// A script of the repository, by its path from the root.
    pub fn script(&self, path: &str) -> Command {
        self.command(self.repository.join(path))
    }

    /// The static checks `script` runs on what `app` generated, with its own `arguments` after the
    /// app.
    pub fn check_statically(
        &self,
        script: &str,
        app: &Utf8Path,
        arguments: &[&str],
    ) -> anyhow::Result<()> {
        let mut checks = self.script(script);

        checks.arg(app).args(arguments);

        run_step(&format!("static checks of {app}"), &mut checks)
    }
}

/// Runs `command` with its output streamed and says how long it took; a failure names `title`.
pub fn run_step(title: &str, command: &mut Command) -> anyhow::Result<()> {
    println!("ci app: {title}");

    let started = Instant::now();
    let status = command.status().with_context(|| {
        let program = command.get_program().to_string_lossy();

        format!("ci app: {title}: cannot start {program}")
    })?;

    if !status.success() {
        anyhow::bail!("ci app: {title} failed ({status})");
    }

    println!("ci app: {title}: done in {} s", started.elapsed().as_secs());

    Ok(())
}
