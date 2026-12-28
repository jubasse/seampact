//! Workspace tasks of the Rust port, run as `cargo xtask <task>` from anywhere in the workspace.

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "xtask reports gate steps on the terminal"
)]

#[cfg(feature = "compiler")]
mod bless;
mod ci;
#[cfg(feature = "compiler")]
mod compiler_tasks;
mod deps;
#[cfg(feature = "compiler")]
mod gate;
#[cfg(feature = "compiler")]
mod gate_stamp;
mod gate_steps;
#[cfg(feature = "compiler")]
mod git;
#[cfg(feature = "compiler")]
mod oracle;
mod outcome;
mod prerequisite;
mod release_binary;
#[cfg(feature = "compiler")]
mod release_gate;

use std::path::Path;
use std::process::ExitCode;

use anyhow::Context;
use camino::Utf8PathBuf;

const USAGE: &str = "usage: cargo xtask (gate [--fail-fast] | oracle [<glob>] [--half <name> | --tool <name>] [--time-limit <seconds>] [--all-mismatches] | oracle --bless [<glob>] [--tool <name>] [--time-limit <seconds>] | ci (plan (--base <revision> [--head <revision>] | --all) | checks [<step>..] | test [--workspace | <crate>..] | oracle [--all | --half=<name> | --tool=<name> | --fixtures=<directory>].. | binary --out <file> | app <name> --binary <file> [--dir <new>] | typescript [<filter>..] | runtime <name>))";

/// The exit code of a command line that names no known task or selects nothing.
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("xtask: {error:#}");

            ExitCode::FAILURE
        }
    }
}

fn run() -> anyhow::Result<ExitCode> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let workspace_root = workspace_root()?;

    match arguments.split_first() {
        Some((task, ci_arguments)) if task == "ci" => {
            ci::run(&workspace_root, ci_arguments).unwrap_or_else(|| Ok(usage_error(None)))
        }
        Some((task, task_arguments)) if task == "gate" || task == "oracle" => {
            run_compiler_task(&workspace_root, task, task_arguments)
        }
        _ => Ok(usage_error(None)),
    }
}

#[cfg(feature = "compiler")]
fn run_compiler_task(
    workspace_root: &camino::Utf8Path,
    task: &str,
    arguments: &[String],
) -> anyhow::Result<ExitCode> {
    if task == "gate" {
        return Ok(compiler_tasks::run_gate_command(workspace_root, arguments));
    }

    compiler_tasks::run_oracle_command(workspace_root, arguments)
}

#[cfg(not(feature = "compiler"))]
fn run_compiler_task(
    _workspace_root: &camino::Utf8Path,
    task: &str,
    _arguments: &[String],
) -> anyhow::Result<ExitCode> {
    anyhow::bail!("{task} links the compiler: run cargo xtask {task}, not cargo xtask-light")
}

fn usage_error(problem: Option<&str>) -> ExitCode {
    if let Some(problem) = problem {
        eprintln!("xtask: {problem}");
    }

    eprintln!("{USAGE}");

    ExitCode::from(EXIT_USAGE)
}

/// The workspace root: the parent of this crate's directory.
fn workspace_root() -> anyhow::Result<Utf8PathBuf> {
    let manifest_directory = Path::new(env!("CARGO_MANIFEST_DIR"));

    let parent = manifest_directory
        .parent()
        .with_context(|| format!("{} has no parent directory", manifest_directory.display()))?;

    Utf8PathBuf::from_path_buf(parent.to_path_buf())
        .map_err(|path| anyhow::anyhow!("{} is not a UTF-8 path", path.display()))
}
