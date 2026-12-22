//! The `boot` profile: the sample app started once per case, in a process of its own with the
//! case's variant, and checked to start or to refuse with the named diagnostic (ADR 0015
//! "Boot tests").

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::time::Instant;

use seampact_js::is_ecmascript_white_space;
use seampact_json::{JsonValue, stringify_json};
use seampact_test_harness::{CaseResult, SuiteProfile, SuiteReport};

use crate::app_process::{AppCommand, AppEvent, AppProcess, output_tail};
use crate::boot_expectation::{BootExpectation, BootVariant};
use crate::runner::{check_case_profiles, check_refused_cases, refusal_of};
use crate::server_case::{CaseBody, ServerCase};
use crate::server_suite_error::ServerSuiteError;

/// The line a boot process writes once the app has started, before it exits with 0.
const STARTED_LINE: &str = "seampact-suite: started";

/// What a boot run starts, and the cases it leaves out.
#[derive(Debug)]
pub struct BootRun<'run> {
    /// The server target the sample app was built with, as the report names it.
    pub target: &'run str,
    /// The command that starts the sample app.
    pub app: AppCommand<'run>,
    /// Cases the sample app does not run, by case id, with the reason the report names.
    pub refusals: &'run BTreeMap<String, String>,
}

#[derive(Debug)]
struct BootAttempt {
    end: BootEnd,
    output: String,
}

#[derive(Debug, Clone, Copy)]
enum BootEnd {
    /// The exit code; `None` when a signal ended the process.
    Exited(Option<i32>),
    TimedOut,
}

/// Starts the app once for each of `cases` in order; a case that is refused or applies to other
/// targets starts none.
///
/// # Errors
///
/// A case does not run in the `boot` profile, a refusal names a case the run does not hold or the
/// command cannot run.
pub fn run_boot_suite(
    run: &BootRun<'_>,
    cases: &[ServerCase],
) -> Result<SuiteReport, ServerSuiteError> {
    check_case_profiles(cases, &SuiteProfile::Boot)?;
    check_refused_cases(run.refusals, cases)?;

    let results = cases
        .iter()
        .map(|case| {
            if let Some(reason) = refusal_of(case, run.refusals, run.target) {
                return Ok(CaseResult::refused(&case.header, run.target, reason));
            }

            let CaseBody::Boot(expectation) = &case.body else {
                return Err(ServerSuiteError::NotABootCase {
                    id: case.header.id.clone(),
                });
            };
            let (variant, _) = parts_of(expectation);
            let attempt = boot_attempt(&run.app, variant)?;

            Ok(CaseResult::ran(
                &case.header,
                run.target,
                boot_failures(expectation, &attempt),
            ))
        })
        .collect::<Result<Vec<_>, ServerSuiteError>>()?;

    Ok(SuiteReport::new(
        run.target.to_owned(),
        SuiteProfile::Boot,
        results,
    ))
}

/// The variant, and the diagnostic texts of an app that must refuse.
fn parts_of(expectation: &BootExpectation) -> (BootVariant, Option<&[String]>) {
    match expectation {
        BootExpectation::Starts { variant } => (*variant, None),
        BootExpectation::Refuses {
            variant,
            diagnostic,
        } => (*variant, Some(diagnostic)),
    }
}

fn boot_attempt(
    command: &AppCommand<'_>,
    variant: BootVariant,
) -> Result<BootAttempt, ServerSuiteError> {
    let mut app =
        AppProcess::start(command, variant).map_err(|source| ServerSuiteError::AppNotRun {
            program: command.program.to_owned(),
            source,
        })?;
    let mut output = Vec::new();
    let event = app.watch(Instant::now() + command.start_timeout, |line| {
        output.extend(line.bytes);

        None::<Infallible>
    });
    let stopped = app.stop();
    let end = match event.map_err(ServerSuiteError::AppProcess)? {
        AppEvent::Found(never) => match never {},
        AppEvent::Exited(status) => BootEnd::Exited(status.code()),
        AppEvent::TimedOut => BootEnd::TimedOut,
    };

    stopped.map_err(ServerSuiteError::AppProcess)?;

    Ok(BootAttempt {
        end,
        output: String::from_utf8_lossy(&output).into_owned(),
    })
}

/// Each way the boot attempt differs from the expectation.
fn boot_failures(expectation: &BootExpectation, attempt: &BootAttempt) -> Vec<String> {
    let (variant, diagnostic) = parts_of(expectation);
    let variant = variant.as_str();
    let started = attempt.output.contains(STARTED_LINE);
    let tail = JsonValue::text(&output_tail(&attempt.output));
    let quoted = format!("output: {}", stringify_json(&tail));
    let BootEnd::Exited(exit_code) = attempt.end else {
        return vec![format!(
            "the '{variant}' app neither started nor exited in time; {quoted}"
        )];
    };
    let Some(diagnostic) = diagnostic else {
        if started && exit_code == Some(0) {
            return Vec::new();
        }

        let exit_code = exit_code.map_or_else(|| "undefined".to_owned(), |code| code.to_string());

        return vec![format!(
            "the '{variant}' app did not start (exit {exit_code}); {quoted}"
        )];
    };

    if started || exit_code == Some(0) {
        return vec![format!(
            "the '{variant}' app started, expected a refusal; {quoted}"
        )];
    }

    let written = without_white_space(&attempt.output);
    let missing: Vec<String> = diagnostic
        .iter()
        .filter(|text| !written.contains(&without_white_space(text)))
        .map(|text| stringify_json(&JsonValue::text(text)))
        .collect();

    if missing.is_empty() {
        return Vec::new();
    }

    vec![format!(
        "the '{variant}' app refused without {}; {quoted}",
        missing.join(", ")
    )]
}

// A console wraps a long diagnostic at its width, even inside a quoted name: its white space is
// presentation.
fn without_white_space(text: &str) -> String {
    text.chars()
        .filter(|character| !is_ecmascript_white_space(*character))
        .collect()
}
