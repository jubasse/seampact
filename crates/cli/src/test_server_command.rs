//! `seampact test server`: sends the server conformance cases to a running server.

use std::collections::BTreeMap;

use camino::Utf8PathBuf;
use seampact_cli_config::{CliIo, printable_field, unlocated_problem};
use seampact_diagnostics::InternalError;
use seampact_test_harness::{CaseOutcome, HarnessError, SuiteProfile, SuiteReport};
use seampact_test_server::{
    DEFAULT_REQUEST_TIMEOUT, ServerCase, ServerSuiteError, SuiteCredentials, SuiteRun,
    report_file_of, run_suite, shipped_cases,
};

use crate::{CliError, EXIT_REFUSED, EXIT_SUCCESS, refuse};

/// The cases that run on a sample app started with a boot variant, with the variant.
const VARIANT_APP_CASES: [(&str, &str); 1] =
    [("mount-mismatch-refused-at-first-request", "mount-mismatch")];

/// What `test server` was asked.
#[derive(Debug)]
pub(crate) struct TestServerOptions {
    /// The server target, as the report names it.
    pub(crate) target: String,
    /// The URL the server answers at.
    pub(crate) base_url: String,
    /// The profiles to run, in command-line order.
    pub(crate) profiles: Vec<SuiteProfile>,
    /// The apis the server serves; `None` for every one.
    pub(crate) apis: Option<Vec<String>>,
    /// The directory of the report files; `None` to write none.
    pub(crate) report_directory: Option<Utf8PathBuf>,
}

/// Runs each profile against the server and answers the exit code: refused when a case fails or
/// a profile passes none.
///
/// # Errors
///
/// [`CliError::Io`] when a report cannot be written, [`CliError::Internal`] for a bug in the
/// embedded cases.
pub(crate) fn test_server_command(
    options: &TestServerOptions,
    io: &mut dyn CliIo,
) -> Result<i32, CliError> {
    let cases = shipped_cases().map_err(harness_error)?;
    let mut exit_code = EXIT_SUCCESS;

    for profile in &options.profiles {
        let report = run_profile(options, profile, &cases)?;

        if let Some(directory) = &options.report_directory {
            report
                .write(&report_file_of(directory, profile))
                .map_err(harness_error)?;
        }

        print_cases(profile, &report, io);

        if report.count(CaseOutcome::Passed) == 0 {
            exit_code = refuse(
                io,
                &[unlocated_problem(
                    "test.nothing-proved",
                    format!(
                        "No case of the '{profile}' profile passed, so the run proves nothing."
                    ),
                    "Check the failures above, `--base-url`, `--apis` and `--target`.",
                )],
            );
        } else if report.count(CaseOutcome::Failed) > 0 {
            exit_code = EXIT_REFUSED;
        }
    }

    Ok(exit_code)
}

fn run_profile(
    options: &TestServerOptions,
    profile: &SuiteProfile,
    cases: &[ServerCase],
) -> Result<SuiteReport, CliError> {
    let selected: Vec<ServerCase> = cases
        .iter()
        .filter(|case| case.header.runs_in_profile(profile))
        .cloned()
        .collect();
    let refusals = refusals_of(options, &selected);
    let credentials = SuiteCredentials::reference();
    let run = SuiteRun {
        base_url: &options.base_url,
        target: &options.target,
        profile,
        credentials: &credentials,
        reader: None,
        refusals: &refusals,
        request_timeout: DEFAULT_REQUEST_TIMEOUT,
    };

    run_suite(&run, &selected).map_err(suite_error)
}

// The cases this run cannot send, by id: those reaching an api the server does not serve, and
// those a variant app takes.
fn refusals_of(options: &TestServerOptions, cases: &[ServerCase]) -> BTreeMap<String, String> {
    let mut refusals = BTreeMap::new();

    for case in cases {
        let id = &case.header.id;

        if case
            .header
            .outside_targets_reason(&options.target)
            .is_some()
        {
            continue;
        }

        let unserved: Vec<&str> = options.apis.as_ref().map_or_else(Vec::new, |served| {
            case.header
                .apis
                .iter()
                .filter(|api| !served.contains(api))
                .map(String::as_str)
                .collect()
        });
        let variant = VARIANT_APP_CASES
            .iter()
            .find(|(variant_case, _)| variant_case == id);

        if !unserved.is_empty() {
            refusals.insert(
                id.clone(),
                format!(
                    "the case reaches {}, which the app does not serve",
                    unserved.join(", ")
                ),
            );
        } else if let Some((_, variant)) = variant {
            refusals.insert(
                id.clone(),
                format!("runs on the '{variant}' app, which `test server` does not start yet"),
            );
        }
    }

    refusals
}

/// Prints each failure, the refused cases and the count of each outcome.
fn print_cases(profile: &SuiteProfile, report: &SuiteReport, io: &mut dyn CliIo) {
    for case in report.cases() {
        for failure in case.failures() {
            io.stderr(&format!(
                "{profile} {}: {}\n",
                case.id(),
                printable_field(failure)
            ));
        }
    }

    let refused: Vec<&str> = report
        .cases()
        .iter()
        .filter(|case| case.outcome() == CaseOutcome::Refused)
        .map(seampact_test_harness::CaseResult::id)
        .collect();

    if !refused.is_empty() {
        io.stdout(&format!(
            "Refused, for the reason `--report-dir` writes: {}.\n",
            refused.join(", ")
        ));
    }

    io.stdout(&format!(
        "Server cases, {profile} profile: {} passed, {} failed, {} refused.\n",
        report.count(CaseOutcome::Passed),
        report.count(CaseOutcome::Failed),
        refused.len()
    ));
}

fn suite_error(error: ServerSuiteError) -> CliError {
    match error {
        ServerSuiteError::Harness(harness) => harness_error(harness),
        other => InternalError::new(other.to_string()).into(),
    }
}

fn harness_error(error: HarnessError) -> CliError {
    match error {
        HarnessError::ReportNotWritten { path, source } => CliError::io(path, &source),
        other => InternalError::new(other.to_string()).into(),
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use camino::Utf8PathBuf;

    use crate::{EXIT_USAGE, ProcessIo, run_command};

    fn exit_code_of(line: &[&str]) -> i32 {
        let argv: Vec<OsString> = line.iter().map(OsString::from).collect();
        let mut io = ProcessIo::new(Utf8PathBuf::from("."));

        run_command(&argv, &mut io).unwrap()
    }

    #[test]
    fn a_line_the_command_cannot_run_is_a_usage_error() {
        let complete = [
            "--target",
            "hono",
            "--base-url",
            "http://127.0.0.1:1",
            "--profile",
            "default",
        ];
        let lines: [&[&str]; 6] = [
            &["test"],
            &[
                "test",
                "server",
                "--base-url",
                "http://a",
                "--profile",
                "default",
            ],
            &["test", "server", "--target", "hono", "--profile", "default"],
            &[
                "test",
                "server",
                "--target",
                "hono",
                "--base-url",
                "http://a",
            ],
            &[
                "test",
                "server",
                "--target",
                "h",
                "--base-url",
                "https://a",
                "--profile",
                "default",
            ],
            &[
                "test",
                "server",
                "--target",
                "h",
                "--base-url",
                "http://a",
                "--profile",
                "boot",
            ],
        ];

        for line in lines {
            assert_eq!(exit_code_of(line), EXIT_USAGE, "line {line:?}");
        }

        for profile in ["pack:hal", "adapter:casl", "nothing"] {
            let line: Vec<&str> = ["test", "server"]
                .into_iter()
                .chain(complete)
                .chain(["--profile", profile])
                .collect();

            assert_eq!(exit_code_of(&line), EXIT_USAGE, "profile {profile}");
        }
    }
}
