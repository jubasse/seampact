//! `ci runtime <name>`: the checks of a runtime library that is its own workspace, named as the
//! `runtimes` output of `ci plan` names it.

use std::process::{Command, ExitCode};

use anyhow::Context;
use camino::Utf8Path;

use super::selection_table::Runtime;
use crate::usage_error;

/// One cargo command run in the directory of the Rust runtime.
struct RuntimeStep {
    arguments: &'static str,
    rustdoc_flags: Option<&'static str>,
}

const fn step(arguments: &'static str) -> RuntimeStep {
    RuntimeStep {
        arguments,
        rustdoc_flags: None,
    }
}

const RUST_DIRECTORY: &str = "rust";
const GO_DIRECTORY: &str = "go";

/// The checks of `rust/`. The last toolchains named are the oldest ones it promises: the crate
/// builds on the first, its tests pass with every feature on the second.
const RUST_STEPS: [RuntimeStep; 11] = [
    step("fmt --all --check"),
    step("clippy --workspace --all-targets --all-features -- -D warnings"),
    step("clippy --workspace --all-targets -- -D warnings"),
    step("nextest run --workspace --all-features"),
    step("nextest run --workspace"),
    step("test --doc --workspace --all-features"),
    RuntimeStep {
        arguments: "doc --workspace --no-deps --all-features",
        rustdoc_flags: Some("-D warnings"),
    },
    step(
        "nextest run --workspace --all-features --features serde_json/arbitrary_precision,serde_json/preserve_order",
    ),
    step("+1.85.0 build -p seampact-runtime --locked --target-dir target/msrv"),
    step("+1.88.0 test -p seampact-runtime --all-features --locked --target-dir target/msrv188"),
    step("deny check"),
];

/// Runs the checks of the runtime `words` names.
pub fn run_runtime(workspace_root: &Utf8Path, words: &[String]) -> anyhow::Result<ExitCode> {
    let [name] = words else {
        return Ok(usage_error(Some("ci runtime takes one runtime name")));
    };

    if name == Runtime::Rust.as_str() {
        return run_rust_steps(&workspace_root.join(RUST_DIRECTORY));
    }

    if name == Runtime::Go.as_str() {
        return Ok(refuse_unchecked_go(workspace_root));
    }

    let problem = format!(
        "`{name}` is no runtime: name {} or {}",
        Runtime::Rust.as_str(),
        Runtime::Go.as_str()
    );

    Ok(usage_error(Some(&problem)))
}

/// Runs every step, so one run reports every failure.
fn run_rust_steps(directory: &Utf8Path) -> anyhow::Result<ExitCode> {
    let mut failed = Vec::new();

    for step in &RUST_STEPS {
        println!("ci runtime: cargo {}", step.arguments);

        let mut command = Command::new("cargo");

        command
            .args(step.arguments.split_whitespace())
            .current_dir(directory);

        if let Some(flags) = step.rustdoc_flags {
            command.env("RUSTDOCFLAGS", flags);
        }

        let status = command
            .status()
            .with_context(|| format!("cannot start cargo in {directory}"))?;

        if !status.success() {
            failed.push(format!("cargo {}", step.arguments));
        }
    }

    if failed.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }

    eprintln!("ci runtime: failed: {}", failed.join("; "));

    Ok(ExitCode::FAILURE)
}

/// The Go modules have no check here yet: that passes only while there is nothing to check.
fn refuse_unchecked_go(workspace_root: &Utf8Path) -> ExitCode {
    if !workspace_root.join(GO_DIRECTORY).exists() {
        println!("ci runtime: no {GO_DIRECTORY}/ directory yet, nothing to check");

        return ExitCode::SUCCESS;
    }

    eprintln!(
        "ci runtime: {GO_DIRECTORY}/ has no check: add its steps to xtask/src/ci/runtime.rs and its toolchain to .github/workflows/ci-fast.yml"
    );

    ExitCode::FAILURE
}
