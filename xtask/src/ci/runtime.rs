//! `ci runtime <name>`: the checks of a runtime library that is its own workspace, named as the
//! `runtimes` output of `ci plan` names it.

use std::process::{Command, ExitCode};

use anyhow::{Context, ensure};
use camino::{Utf8Path, Utf8PathBuf};

use super::selection_table::Runtime;
use crate::usage_error;

/// One command run in the directory of a runtime library.
struct RuntimeStep {
    program: &'static str,
    arguments: &'static str,
    rustdoc_flags: Option<&'static str>,
}

impl RuntimeStep {
    fn command_line(&self) -> String {
        format!("{} {}", self.program, self.arguments)
    }
}

const fn cargo(arguments: &'static str) -> RuntimeStep {
    program_step("cargo", arguments)
}

const fn program_step(program: &'static str, arguments: &'static str) -> RuntimeStep {
    RuntimeStep {
        program,
        arguments,
        rustdoc_flags: None,
    }
}

const RUST_DIRECTORY: &str = "rust";
const GO_DIRECTORY: &str = "go";

/// The checks of `rust/`. The last toolchains named are the oldest ones it promises: the crate
/// builds on the first, its tests pass with every feature on the second.
const RUST_STEPS: [RuntimeStep; 11] = [
    cargo("fmt --all --check"),
    cargo("clippy --workspace --all-targets --all-features -- -D warnings"),
    cargo("clippy --workspace --all-targets -- -D warnings"),
    cargo("nextest run --workspace --all-features"),
    cargo("nextest run --workspace"),
    cargo("test --doc --workspace --all-features"),
    RuntimeStep {
        program: "cargo",
        arguments: "doc --workspace --no-deps --all-features",
        rustdoc_flags: Some("-D warnings"),
    },
    cargo(
        "nextest run --workspace --all-features --features serde_json/arbitrary_precision,serde_json/preserve_order",
    ),
    cargo("+1.85.0 build -p seampact-runtime -p seampact-axum --locked --target-dir target/msrv"),
    cargo("+1.88.0 test -p seampact-runtime --all-features --locked --target-dir target/msrv188"),
    cargo("deny check"),
];

/// The checks of each module of `go/`. The linter holds the formatters too.
const GO_STEPS: [RuntimeStep; 3] = [
    program_step("go", "vet ./..."),
    program_step("go", "test -race ./..."),
    program_step("golangci-lint", "run --config ../.golangci.yml ./..."),
];

/// Runs the checks of the runtime `words` names.
pub fn run_runtime(workspace_root: &Utf8Path, words: &[String]) -> anyhow::Result<ExitCode> {
    let [name] = words else {
        return Ok(usage_error(Some("ci runtime takes one runtime name")));
    };

    if name == Runtime::Rust.as_str() {
        return run_steps(&[workspace_root.join(RUST_DIRECTORY)], &RUST_STEPS);
    }

    if name == Runtime::Go.as_str() {
        let modules = go_modules(&workspace_root.join(GO_DIRECTORY))?;

        return run_steps(&modules, &GO_STEPS);
    }

    let problem = format!(
        "`{name}` is no runtime: name {} or {}",
        Runtime::Rust.as_str(),
        Runtime::Go.as_str()
    );

    Ok(usage_error(Some(&problem)))
}

/// Runs every step in every directory, so one run reports every failure.
fn run_steps(directories: &[Utf8PathBuf], steps: &[RuntimeStep]) -> anyhow::Result<ExitCode> {
    let mut failed = Vec::new();

    for directory in directories {
        for step in steps {
            if !run_step(directory, step)? {
                failed.push(format!("{} in {directory}", step.command_line()));
            }
        }
    }

    if failed.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }

    eprintln!("ci runtime: failed: {}", failed.join("; "));

    Ok(ExitCode::FAILURE)
}

fn run_step(directory: &Utf8Path, step: &RuntimeStep) -> anyhow::Result<bool> {
    println!("ci runtime: {} in {directory}", step.command_line());

    let mut command = Command::new(step.program);

    command
        .args(step.arguments.split_whitespace())
        .current_dir(directory);

    if let Some(flags) = step.rustdoc_flags {
        command.env("RUSTDOCFLAGS", flags);
    }

    let status = command
        .status()
        .with_context(|| format!("cannot start {} in {directory}", step.program))?;

    Ok(status.success())
}

/// The Go modules, each a directory of its own, so a new one is checked as soon as it exists.
fn go_modules(go_directory: &Utf8Path) -> anyhow::Result<Vec<Utf8PathBuf>> {
    let entries = go_directory
        .read_dir_utf8()
        .with_context(|| format!("cannot list {go_directory}"))?;

    let mut modules = Vec::new();

    for entry in entries {
        let path = entry
            .with_context(|| format!("cannot list {go_directory}"))?
            .into_path();

        if path.join("go.mod").exists() {
            modules.push(path);
        }
    }

    ensure!(!modules.is_empty(), "{go_directory} holds no Go module");
    modules.sort();

    Ok(modules)
}
