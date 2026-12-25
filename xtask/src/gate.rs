//! The local gate of the Rust port (PORTING.md section 8): its steps, then the oracle and the
//! release build, and the fail-fast order.

use camino::Utf8Path;

use crate::gate_steps::{Step, StepPhase, command_and_deps_steps, run_batch};
use crate::oracle::oracle_gate_step;
use crate::outcome::StepReport;
use crate::release_gate::{RELEASE_STEP, release_gate_step};

/// The name of the oracle step, run after the command steps in the report.
const ORACLE_STEP: &str = "oracle";

/// How much of the gate a run does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateMode {
    /// Every step runs, whatever fails: the gate before hand-back.
    Full,
    /// The steps that only read run first; the build and test steps are left out when one fails.
    FailFast,
}

/// Runs the gate steps and returns their reports in step order, the deps step, the oracle, then
/// the release step last.
///
/// The steps of one batch run at the same time: the command steps are separate processes and the
/// oracle runs in this one, so a slow build waits on cargo's own lock, not on this code. A failed
/// step does not stop its batch, so one run reports every step it ran.
pub fn run_gate(workspace_root: &Utf8Path, mode: GateMode) -> Vec<StepReport> {
    let mut steps = command_and_deps_steps();

    steps.extend([
        Step::InProcess {
            name: ORACLE_STEP,
            phase: StepPhase::Tests,
            run: oracle_gate_step,
        },
        Step::InProcess {
            name: RELEASE_STEP,
            phase: StepPhase::Tests,
            run: release_gate_step,
        },
    ]);

    match mode {
        GateMode::Full => run_batch(&steps, workspace_root),
        GateMode::FailFast => run_fail_fast(&steps, workspace_root),
    }
}

fn run_fail_fast(steps: &[Step], workspace_root: &Utf8Path) -> Vec<StepReport> {
    let (checks, tests): (Vec<Step>, Vec<Step>) = steps
        .iter()
        .partition(|step| step.phase() == StepPhase::Checks);

    let mut reports = run_batch(&checks, workspace_root);

    let test_reports = if reports.iter().any(|report| report.outcome.is_failure()) {
        tests
            .iter()
            .map(|step| {
                StepReport::not_run(step.name(), "an earlier step failed under --fail-fast")
            })
            .collect()
    } else {
        run_batch(&tests, workspace_root)
    };

    reports.extend(test_reports);
    reports.sort_by_key(|report| {
        steps
            .iter()
            .position(|step| step.name() == report.outcome.step())
    });

    reports
}
