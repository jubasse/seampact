//! `ci checks`: the steps of the gate that only read the workspace.

use std::process::ExitCode;

use camino::Utf8Path;

use crate::gate_steps::{Step, StepPhase, command_and_deps_steps, print_reports, run_batch};
use crate::usage_error;

/// Runs the check steps `names` asks for, every one when it names none.
pub fn run_checks(workspace_root: &Utf8Path, names: &[String]) -> ExitCode {
    let steps = match selected_checks(names) {
        Ok(steps) => steps,
        Err(problem) => return usage_error(Some(&problem)),
    };
    let reports = run_batch(&steps, workspace_root);

    print_reports(&reports);

    if reports.iter().any(|report| report.outcome.is_failure()) {
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

/// The check steps of the gate that `names` asks for, in report order.
fn selected_checks(names: &[String]) -> Result<Vec<Step>, String> {
    let mut checks = command_and_deps_steps();

    checks.retain(|step| step.phase() == StepPhase::Checks);

    let known: Vec<&str> = checks.iter().map(|step| step.name()).collect();

    if let Some(unknown) = names.iter().find(|name| !known.contains(&name.as_str())) {
        return Err(format!(
            "`{unknown}` is no check step: name some of {}",
            known.join(", ")
        ));
    }

    if !names.is_empty() {
        checks.retain(|step| names.iter().any(|name| name == step.name()));
    }

    Ok(checks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names_of(asked: &[&str]) -> Result<Vec<&'static str>, String> {
        let asked: Vec<String> = asked.iter().map(|name| (*name).to_owned()).collect();

        selected_checks(&asked).map(|steps| steps.iter().map(|step| step.name()).collect())
    }

    #[test]
    fn no_name_runs_every_check_step_and_no_test_step() {
        assert_eq!(
            names_of(&[]).unwrap(),
            ["fmt", "clippy", "deny", "machete", "trace", "deps"]
        );
        assert_eq!(names_of(&["deps", "fmt"]).unwrap(), ["fmt", "deps"]);
    }

    #[test]
    fn a_name_that_is_no_check_step_is_refused() {
        for unknown in ["nextest", "oracle", "lint"] {
            let refusal = names_of(&["fmt", unknown]).err();

            assert!(
                refusal.is_some_and(|problem| problem.contains(unknown)),
                "{unknown}"
            );
        }
    }
}
