//! The steps of the gate that do not link the compiler, and how a batch of steps runs.

use std::process::Command;
use std::thread;

use camino::Utf8Path;

use crate::deps::{DEPS_STEP, deps_gate_step};
use crate::outcome::{StepOutcome, StepReport};
use crate::prerequisite::missing_node_modules_problem;

/// Whether a step only reads the workspace or builds and runs it: fail-fast runs the first kind
/// before starting the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepPhase {
    Checks,
    Tests,
}

/// One gate step that runs a command from the workspace root.
pub struct CommandStep {
    name: &'static str,
    phase: StepPhase,
    program: &'static str,
    pub arguments: &'static [&'static str],
    needs_node_modules: bool,
}

/// The test step, which `ci test` runs on the selected crates.
pub const NEXTEST_STEP: CommandStep = CommandStep {
    name: "nextest",
    phase: StepPhase::Tests,
    program: "cargo",
    arguments: &["nextest", "run", "--workspace", "--run-ignored", "all"],
    needs_node_modules: false,
};

/// The commands of PORTING.md section 8, then the trace check, in report order.
const COMMAND_STEPS: &[CommandStep] = &[
    CommandStep {
        name: "fmt",
        phase: StepPhase::Checks,
        program: "cargo",
        arguments: &["fmt", "--all", "--check"],
        needs_node_modules: false,
    },
    CommandStep {
        name: "clippy",
        phase: StepPhase::Checks,
        program: "cargo",
        arguments: &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--quiet",
            "--",
            "-D",
            "warnings",
        ],
        needs_node_modules: false,
    },
    NEXTEST_STEP,
    CommandStep {
        name: "deny",
        phase: StepPhase::Checks,
        program: "cargo",
        arguments: &["deny", "check"],
        needs_node_modules: false,
    },
    CommandStep {
        name: "machete",
        phase: StepPhase::Checks,
        // Started as `cargo machete` under `cargo run`, it reads `machete` as a path to scan.
        program: "cargo-machete",
        arguments: &[],
        needs_node_modules: false,
    },
    CommandStep {
        name: "trace",
        phase: StepPhase::Checks,
        program: "node",
        arguments: &["scripts/rust/trace-check.ts"],
        needs_node_modules: true,
    },
];

/// The stack of a step thread: the oracle recurses deeper in a debug build than the default 2 MiB
/// of a spawned thread allows (the main thread has 8 MiB).
const STEP_STACK_BYTES: usize = 64 * 1024 * 1024;

/// One step of the gate.
#[derive(Clone, Copy)]
pub enum Step {
    Command(&'static CommandStep),
    /// A step that runs in this process.
    InProcess {
        name: &'static str,
        phase: StepPhase,
        run: fn(&Utf8Path) -> StepReport,
    },
}

impl Step {
    pub fn name(self) -> &'static str {
        match self {
            Self::Command(step) => step.name,
            Self::InProcess { name, .. } => name,
        }
    }

    pub fn phase(self) -> StepPhase {
        match self {
            Self::Command(step) => step.phase,
            Self::InProcess { phase, .. } => phase,
        }
    }

    fn run(self, workspace_root: &Utf8Path) -> StepReport {
        match self {
            Self::Command(step) => run_command_step(step, workspace_root),
            Self::InProcess { run, .. } => run(workspace_root),
        }
    }
}

/// The command steps, then the deps step, in report order.
pub fn command_and_deps_steps() -> Vec<Step> {
    let deps_step = Step::InProcess {
        name: DEPS_STEP,
        phase: StepPhase::Checks,
        run: deps_gate_step,
    };

    COMMAND_STEPS
        .iter()
        .map(Step::Command)
        .chain([deps_step])
        .collect()
}

/// Prints what each step wrote, in step order, then one line a step.
pub fn print_reports(reports: &[StepReport]) {
    for report in reports {
        print!("{}", report.stdout);
        eprint!("{}", report.stderr);
    }

    for report in reports {
        println!("{}", report.outcome);
    }
}

/// Runs `steps` at the same time and gives their reports in the order of `steps`.
pub fn run_batch(steps: &[Step], workspace_root: &Utf8Path) -> Vec<StepReport> {
    thread::scope(|scope| {
        let workers: Vec<_> = steps
            .iter()
            .map(|step| {
                let worker = thread::Builder::new()
                    .name(format!("gate-{}", step.name()))
                    .stack_size(STEP_STACK_BYTES)
                    .spawn_scoped(scope, || step.run(workspace_root));

                (step.name(), worker)
            })
            .collect();

        workers
            .into_iter()
            .map(|(name, worker)| match worker {
                Ok(worker) => worker
                    .join()
                    .unwrap_or_else(|_| StepReport::failed_with(name, "the step thread panicked")),
                Err(error) => StepReport::failed_with(
                    name,
                    &format!("{name}: cannot start its thread: {error}"),
                ),
            })
            .collect()
    })
}

fn run_command_step(step: &CommandStep, workspace_root: &Utf8Path) -> StepReport {
    if step.needs_node_modules
        && let Some(problem) = missing_node_modules_problem(workspace_root)
    {
        return StepReport::failed_with(step.name, &format!("{}: {problem}", step.name));
    }

    let output = Command::new(step.program)
        .args(step.arguments)
        .current_dir(workspace_root)
        .output();

    match output {
        Ok(output) => StepReport {
            outcome: if output.status.success() {
                StepOutcome::Passed { step: step.name }
            } else {
                StepOutcome::Failed { step: step.name }
            },
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        },
        Err(error) => StepReport::failed_with(
            step.name,
            &format!("{}: cannot start {}: {error}", step.name, step.program),
        ),
    }
}
