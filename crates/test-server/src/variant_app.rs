//! The HTTP cases only a misconfigured app shows, sent to the app started with their variant in
//! place of the running server.

use std::collections::BTreeMap;
use std::time::Instant;

use seampact_test_harness::SuiteReport;

use crate::app_process::{AppCommand, AppEvent, AppProcess, OutputStream, output_tail};
use crate::boot_expectation::BootVariant;
use crate::runner::{SuiteRun, refusal_of, run_suite};
use crate::server_case::ServerCase;
use crate::server_suite_error::ServerSuiteError;

/// The line a variant app writes once it serves, followed by its base URL.
pub const SERVING_LINE_PREFIX: &str = "seampact-suite: serving ";

/// The variant app the case runs on; `None` for a case of the running server.
#[must_use]
pub fn variant_app_of(case_id: &str) -> Option<BootVariant> {
    match case_id {
        "mount-mismatch-refused-at-first-request" => Some(BootVariant::MountMismatch),
        _ => None,
    }
}

/// Runs `cases` as [`run_suite`] does, except that each case of a variant app is sent to that app,
/// started with `app`; the report keeps the order of `cases`.
///
/// # Errors
///
/// As [`run_suite`], or a variant app does not serve.
pub fn run_suite_with_variant_apps(
    run: &SuiteRun<'_>,
    cases: &[ServerCase],
    app: &AppCommand<'_>,
) -> Result<SuiteReport, ServerSuiteError> {
    let mut main_refusals = run.refusals.clone();
    let mut variant_runs: Vec<(BootVariant, Vec<ServerCase>)> = Vec::new();

    for case in cases {
        let Some(variant) = variant_app_of(&case.header.id) else {
            continue;
        };

        if refusal_of(case, run.refusals, run.target).is_some() {
            continue;
        }

        main_refusals.insert(
            case.header.id.clone(),
            format!("runs on the '{}' app", variant.as_str()),
        );

        match variant_runs.iter_mut().find(|(known, _)| *known == variant) {
            Some((_, variant_cases)) => variant_cases.push(case.clone()),
            None => variant_runs.push((variant, vec![case.clone()])),
        }
    }

    let main_run = SuiteRun {
        refusals: &main_refusals,
        ..*run
    };
    let on_main_server = run_suite(&main_run, cases)?;
    let mut on_variant_apps = BTreeMap::new();

    for (variant, variant_cases) in &variant_runs {
        let report = run_on_variant_app(run, *variant, variant_cases, app)?;

        on_variant_apps.extend(
            report
                .cases()
                .iter()
                .map(|result| (result.id().to_owned(), result.clone())),
        );
    }

    let results = on_main_server
        .cases()
        .iter()
        .map(|result| {
            on_variant_apps
                .remove(result.id())
                .unwrap_or_else(|| result.clone())
        })
        .collect();

    Ok(SuiteReport::new(
        run.target.to_owned(),
        run.profile.clone(),
        results,
    ))
}

fn run_on_variant_app(
    run: &SuiteRun<'_>,
    variant: BootVariant,
    cases: &[ServerCase],
    command: &AppCommand<'_>,
) -> Result<SuiteReport, ServerSuiteError> {
    let mut app =
        AppProcess::start(command, variant).map_err(|source| ServerSuiteError::AppNotRun {
            program: command.program.to_owned(),
            source,
        })?;
    let no_refusals = BTreeMap::new();
    let report = serving_url(&mut app, variant, command).and_then(|base_url| {
        let variant_run = SuiteRun {
            base_url: &base_url,
            refusals: &no_refusals,
            ..*run
        };

        run_suite(&variant_run, cases)
    });
    let stopped = app.stop();
    let report = report?;

    stopped.map_err(ServerSuiteError::AppProcess)?;

    Ok(report)
}

fn serving_url(
    app: &mut AppProcess,
    variant: BootVariant,
    command: &AppCommand<'_>,
) -> Result<String, ServerSuiteError> {
    let mut output = String::new();
    let event = app
        .watch(Instant::now() + command.start_timeout, |line| {
            let text = String::from_utf8_lossy(&line.bytes);
            output.push_str(&text);

            if line.stream != OutputStream::Stdout {
                return None;
            }

            text.trim_end_matches(['\n', '\r'])
                .strip_prefix(SERVING_LINE_PREFIX)
                .map(str::to_owned)
        })
        .map_err(ServerSuiteError::AppProcess)?;
    let problem = match event {
        AppEvent::Found(base_url) => return Ok(base_url),
        AppEvent::Exited(status) => {
            let exit_code = status
                .code()
                .map_or_else(|| "null".to_owned(), |code| code.to_string());

            format!("exited with {exit_code} before it served")
        }
        AppEvent::TimedOut => format!(
            "did not serve within {} ms",
            command.start_timeout.as_millis()
        ),
    };

    Err(ServerSuiteError::VariantAppNotServing {
        variant: variant.as_str(),
        problem,
        output: output_tail(&output).into_owned(),
    })
}
