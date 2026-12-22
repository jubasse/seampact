//! `seampact test client`: the scripted cases served on a local port, the driver that calls the
//! generated client, and the judgement of each case.

use std::process::{Command as DriverProcess, ExitStatus};

use camino::{Utf8Path, Utf8PathBuf};
use seampact_cli_config::{CliIo, printable_field, unlocated_problem};
use seampact_diagnostics::InternalError;
use seampact_test_client::{
    ClientSession, ClientSuiteError, DEFAULT_APIS, FakeServer, ReferenceContract, RunOptions,
    embedded_case_values,
};
use seampact_test_harness::{CaseOutcome, HarnessError, SuiteProfile, SuiteReport};

use crate::run_cli::usage_error;
use crate::{CliError, EXIT_REFUSED, EXIT_SUCCESS, refuse};

/// The environment variable the driver reads the fake server's address from.
const CLIENT_URL_VARIABLE: &str = "SEAMPACT_CLIENT_URL";

/// What one `test client` command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TestClientOptions {
    /// The client target the report names and the cases are chosen for.
    pub(crate) target: String,
    /// The apis the client was generated for; none named means [`DEFAULT_APIS`].
    pub(crate) apis: Vec<String>,
    /// Where to write the report, when asked for.
    pub(crate) report_file: Option<Utf8PathBuf>,
    /// The program that drives the generated client.
    pub(crate) driver_program: String,
    /// The arguments of the driver program.
    pub(crate) driver_arguments: Vec<String>,
}

/// Runs the client cases against the driver and answers the exit code: 0 when the driver ran to
/// its end, no case failed and at least one passed.
///
/// # Errors
///
/// [`CliError::Io`] when the server cannot listen or the report cannot be written,
/// [`CliError::Internal`] for a bug in the embedded contract or cases.
pub(crate) fn test_client_command(
    options: &TestClientOptions,
    io: &mut dyn CliIo,
) -> Result<i32, CliError> {
    let contract = ReferenceContract::compile(&SuiteProfile::Default).map_err(suite_error)?;
    let apis = if options.apis.is_empty() {
        DEFAULT_APIS.map(str::to_owned).to_vec()
    } else {
        options.apis.clone()
    };

    if let Some(unknown_api) = apis.iter().find(|api| !contract.has_api(api)) {
        return Ok(usage_error(
            io,
            &format!("`--apis` names '{unknown_api}', not an api of the reference contract."),
        ));
    }

    let case_values = embedded_case_values().map_err(harness_error)?;
    let run_options = RunOptions {
        target: options.target.clone(),
        apis,
    };
    let session = ClientSession::plan(&contract, &case_values, run_options).map_err(suite_error)?;
    let server = FakeServer::start(session).map_err(suite_error)?;
    let driver_end = run_driver(options, io.cwd(), &server.url());
    let session = server.stop().map_err(suite_error)?;

    let driver_status = match driver_end {
        Ok(status) => status,
        Err(error) => {
            return Ok(refuse(
                io,
                &[unlocated_problem(
                    "test.driver-not-run",
                    format!(
                        "The driver '{}' cannot run: {error}.",
                        options.driver_program
                    ),
                    "Name after `--` a program the working directory can run, as `-- node driver.mts`.",
                )],
            ));
        }
    };
    let protocol_faults = session.faults_without_a_step().to_vec();
    let report = session.into_report();

    if let Some(report_file) = &options.report_file {
        report.write(report_file).map_err(harness_error)?;
    }

    print_cases(&report, io);

    Ok(exit_code_of(&report, &protocol_faults, driver_status, io))
}

fn run_driver(
    options: &TestClientOptions,
    working_directory: &Utf8Path,
    server_url: &str,
) -> std::io::Result<ExitStatus> {
    DriverProcess::new(&options.driver_program)
        .args(&options.driver_arguments)
        .current_dir(working_directory)
        .env(CLIENT_URL_VARIABLE, server_url)
        .status()
}

/// Prints each failure, the refused cases and the count of each outcome.
fn print_cases(report: &SuiteReport, io: &mut dyn CliIo) {
    for case in report.cases() {
        for failure in case.failures() {
            io.stderr(&format!("{}: {}\n", case.id(), printable_field(failure)));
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
            "Refused, for the reason `--report` writes: {}.\n",
            refused.join(", ")
        ));
    }

    io.stdout(&format!(
        "Client cases: {} passed, {} failed, {} refused.\n",
        report.count(CaseOutcome::Passed),
        report.count(CaseOutcome::Failed),
        refused.len()
    ));
}

fn exit_code_of(
    report: &SuiteReport,
    protocol_faults: &[String],
    driver_status: ExitStatus,
    io: &mut dyn CliIo,
) -> i32 {
    let mut problems: Vec<_> = protocol_faults
        .iter()
        .map(|fault| {
            unlocated_problem(
                "test.driver-protocol",
                printable_field(fault),
                "Make the driver get `/__seampact/client/steps`, then post one outcome per step.",
            )
        })
        .collect();

    if !driver_status.success() {
        problems.push(unlocated_problem(
            "test.driver-failed",
            format!("The driver ended with {driver_status}."),
            "Read its output above: a driver exits with 0 once it has posted every outcome.",
        ));
    }

    if report.count(CaseOutcome::Passed) == 0 {
        problems.push(unlocated_problem(
            "test.nothing-proved",
            "No case passed, so the run proves nothing.".to_owned(),
            "Check the failures above, `--apis` and `--target`.",
        ));
    }

    if !problems.is_empty() {
        return refuse(io, &problems);
    }

    if report.count(CaseOutcome::Failed) > 0 {
        return EXIT_REFUSED;
    }

    EXIT_SUCCESS
}

fn suite_error(error: ClientSuiteError) -> CliError {
    match error {
        ClientSuiteError::Listen(source) => CliError::io("127.0.0.1", &source),
        ClientSuiteError::Harness(harness) => harness_error(harness),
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

    use crate::{EXIT_REFUSED, EXIT_USAGE, ProcessIo, run_command};

    fn exit_code_in(working_directory: &str, words: &[&str]) -> i32 {
        let arguments: Vec<OsString> = words.iter().map(OsString::from).collect();
        let mut io = ProcessIo::new(Utf8PathBuf::from(working_directory));

        run_command(&arguments, &mut io).unwrap()
    }

    #[test]
    fn a_test_line_the_command_cannot_read_is_a_usage_error() {
        let lines: [&[&str]; 8] = [
            &["test"],
            &["test", "server"],
            &["test", "client", "--", "driver"],
            &["test", "client", "--target", "", "--", "driver"],
            &["test", "client", "--target", "fetch"],
            &["test", "client", "--target", "fetch", "--"],
            &[
                "test", "client", "--target", "fetch", "stray", "--", "driver",
            ],
            &[
                "test",
                "client",
                "--target",
                "fetch",
                "--apis",
                "tasks,nope",
                "--",
                "driver",
            ],
        ];

        for line in lines {
            assert_eq!(exit_code_in(".", line), EXIT_USAGE, "line {line:?}");
        }
    }

    // The flags after `--` are the driver's, `--watch` included.
    #[cfg(unix)]
    #[test]
    fn a_driver_that_calls_nothing_fails_every_case_and_the_report_says_so() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().to_str().unwrap();

        let exit_code = exit_code_in(
            root,
            &[
                "test",
                "client",
                "--target",
                "fetch",
                "--report",
                "reports/client.json",
                "--",
                "true",
                "--watch",
            ],
        );

        let report = std::fs::read_to_string(directory.path().join("reports/client.json")).unwrap();
        let report: serde_json::Value = serde_json::from_str(&report).unwrap();

        assert_eq!(exit_code, EXIT_REFUSED);
        assert_eq!(report["summary"]["passed"], 0);
        assert!(report["summary"]["failed"].as_u64() > Some(0), "{report}");
    }

    #[test]
    fn a_driver_that_cannot_start_is_refused() {
        let line = [
            "test",
            "client",
            "--target",
            "fetch",
            "--",
            "seampact-no-such-driver",
        ];

        assert_eq!(exit_code_in(".", &line), EXIT_REFUSED);
    }
}
