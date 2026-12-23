//! `seampact test server`: sends the server conformance cases to a running server, or proves the
//! boot cases by starting the app.

use std::collections::BTreeMap;

use camino::{Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;
use seampact_cli_config::{
    AppChecksSettings, CliIo, CliProblem, LoadedAppConfig, ResolvedSource, WarningsSettings,
    printable_field, unlocated_problem,
};
use seampact_diagnostics::InternalError;
use seampact_generate::{LocalBundles, compile_sources};
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_test_harness::{CaseOutcome, HarnessError, SuiteProfile, SuiteReport};
use seampact_test_server::{
    AppCommand, BOOT_VARIANT_VARIABLE, BootRun, ConsumerExpectations, ContractPathReader,
    DEFAULT_APP_TIMEOUT, DEFAULT_REQUEST_TIMEOUT, PackSuite, SERVING_LINE_PREFIX, ServerCase,
    ServerSuiteError, SuiteCredentials, SuiteRun, report_file_of, run_boot_suite, run_suite,
    run_suite_with_variant_apps, shipped_cases, variant_app_of,
};

use crate::{CliError, EXIT_REFUSED, EXIT_SUCCESS, refuse};

/// The name of the contract source and of the config it would sit in, which the diagnostics of
/// `--contract` print.
const CONTRACT_SOURCE: &str = "contract";
const CONTRACT_CONFIG_FILE: &str = "seampact.config.yaml";

/// The contract a pack profile reads, compiled from a directory.
#[derive(Debug)]
pub(crate) struct PackContract {
    /// The directory holding the workspace file.
    pub(crate) directory: Utf8PathBuf,
    /// The apis the app serves, in order; the first applies the pack. Never empty.
    pub(crate) apis: Vec<String>,
}

/// The command after `--`, which starts the sample app.
#[derive(Debug)]
pub(crate) struct AppCommandLine {
    /// The program to run.
    pub(crate) program: String,
    /// Its arguments.
    pub(crate) arguments: Vec<String>,
}

/// What the run proves, and how it reaches the app.
#[derive(Debug)]
pub(crate) enum ServerRun {
    /// `--profile boot`: the command starts the app once per boot case.
    Boot(AppCommandLine),
    /// The HTTP profiles, sent to a running server.
    Http {
        /// The URL the server answers at.
        base_url: String,
        /// The profiles to run, in command-line order.
        profiles: Vec<SuiteProfile>,
        /// The command that starts a case's variant app; without it those cases are refused.
        variant_app: Option<AppCommandLine>,
    },
}

/// What `test server` was asked.
#[derive(Debug)]
pub(crate) struct TestServerOptions {
    /// The server target, as the report names it.
    pub(crate) target: String,
    /// What it runs.
    pub(crate) server_run: ServerRun,
    /// The apis the server serves; `None` for every one.
    pub(crate) apis: Option<Vec<String>>,
    /// The directory of the report files; `None` to write none.
    pub(crate) report_directory: Option<Utf8PathBuf>,
    /// Given exactly when a profile is a pack's.
    pub(crate) pack_contract: Option<PackContract>,
    /// The file of the consumer's refusals and input rule pointers.
    pub(crate) expectations: Option<Utf8PathBuf>,
}

/// One profile ready to send: its cases, the ones it refuses and how it reads the answers.
struct PreparedRun<'ir> {
    profile: SuiteProfile,
    cases: Vec<ServerCase>,
    refusals: BTreeMap<String, String>,
    reader: Option<ContractPathReader<'ir>>,
}

/// Runs each profile and answers the exit code: refused when a case fails, a profile passes none,
/// the app cannot be started or the contract of a pack profile cannot be read.
///
/// # Errors
///
/// [`CliError::Io`] when a report cannot be written or the contract cannot be read,
/// [`CliError::Internal`] for a bug in the embedded cases.
pub(crate) fn test_server_command(
    options: &TestServerOptions,
    io: &mut dyn CliIo,
) -> Result<i32, CliError> {
    let cases = shipped_cases().map_err(harness_error)?;
    let expectations = match consumer_expectations(options, &cases) {
        Ok(expectations) => expectations,
        Err(problem) => return Ok(refuse(io, &[*problem])),
    };

    match &options.server_run {
        ServerRun::Boot(app) => run_boot_profile(options, app, &cases, &expectations, io),
        ServerRun::Http {
            base_url,
            profiles,
            variant_app,
        } => {
            let server = HttpServer {
                base_url,
                variant_app: variant_app.as_ref(),
            };

            run_http_profiles(options, &server, profiles, &cases, &expectations, io)
        }
    }
}

/// The facts of the `--expectations` file, none without one, or the problem refusing it.
fn consumer_expectations(
    options: &TestServerOptions,
    cases: &[ServerCase],
) -> Result<ConsumerExpectations, Box<CliProblem>> {
    let Some(file) = &options.expectations else {
        return Ok(ConsumerExpectations::default());
    };
    let profiles = match &options.server_run {
        ServerRun::Boot(_) => &[SuiteProfile::Boot],
        ServerRun::Http { profiles, .. } => profiles.as_slice(),
    };

    ConsumerExpectations::read(file)
        .and_then(|expectations| {
            expectations.check_refusals(cases, profiles)?;

            Ok(expectations)
        })
        .map_err(|error| {
            Box::new(unlocated_problem(
                "test.expectations",
                format!("The `--expectations` file cannot be used: {error}."),
                "Give a JSON object with `refusals` (case id to reason) and `inputRulePointers` (`crossMember` and `unnamed`), both optional, naming only shipped cases of the run's profiles or of the default, hand-written and boot profiles.",
            ))
        })
}

/// The running server of the HTTP profiles, and the command for its variant apps.
struct HttpServer<'line> {
    base_url: &'line str,
    variant_app: Option<&'line AppCommandLine>,
}

fn run_boot_profile(
    options: &TestServerOptions,
    app: &AppCommandLine,
    cases: &[ServerCase],
    expectations: &ConsumerExpectations,
    io: &mut dyn CliIo,
) -> Result<i32, CliError> {
    let selected: Vec<ServerCase> = cases_of(cases, &SuiteProfile::Boot);
    let mut refusals = refusals_of(options, &selected);
    refusals.extend(expectations.refusals_of(&selected));
    let working_directory = io.cwd().to_owned();
    let run = BootRun {
        target: &options.target,
        app: app_command(app, &working_directory),
        refusals: &refusals,
    };

    match run_boot_suite(&run, &selected) {
        Ok(report) => publish_report(
            options,
            &SuiteProfile::Boot,
            &report,
            "Check the failures above, the command after `--` and `--target`.",
            io,
        ),
        Err(error) => Ok(refuse(io, &[app_problem(error)?])),
    }
}

fn run_http_profiles(
    options: &TestServerOptions,
    server: &HttpServer<'_>,
    profiles: &[SuiteProfile],
    cases: &[ServerCase],
    expectations: &ConsumerExpectations,
    io: &mut dyn CliIo,
) -> Result<i32, CliError> {
    let served_irs = match &options.pack_contract {
        Some(pack_contract) => match served_irs(pack_contract, io)? {
            Ok(irs) => irs,
            Err(problems) => return Ok(refuse(io, &problems)),
        },
        None => Vec::new(),
    };

    // Every profile is prepared before any request, so a contract a pack cannot read sends none.
    let mut prepared = Vec::with_capacity(profiles.len());

    for profile in profiles {
        match prepared_run(options, profile, cases, &served_irs)? {
            Ok(mut run) => {
                // The consumer's reason replaces the one the run computed.
                run.refusals.extend(expectations.refusals_of(&run.cases));
                prepared.push(run);
            }
            Err(problem) => return Ok(refuse(io, &[*problem])),
        }
    }

    let working_directory = io.cwd().to_owned();
    let mut exit_code = EXIT_SUCCESS;

    for run in &prepared {
        let outcome = run_prepared(options, server, &working_directory, expectations, run);
        let profile_exit_code = match outcome {
            Ok(report) => publish_report(
                options,
                &run.profile,
                &report,
                "Check the failures above, `--base-url`, `--apis` and `--target`.",
                io,
            )?,
            Err(error) => refuse(io, &[app_problem(error)?]),
        };

        if profile_exit_code != EXIT_SUCCESS {
            exit_code = profile_exit_code;
        }
    }

    Ok(exit_code)
}

/// Writes and prints the report of a profile, and answers its exit code.
fn publish_report(
    options: &TestServerOptions,
    profile: &SuiteProfile,
    report: &SuiteReport,
    nothing_proved_fix: &str,
    io: &mut dyn CliIo,
) -> Result<i32, CliError> {
    if let Some(directory) = &options.report_directory {
        report
            .write(&report_file_of(directory, profile))
            .map_err(harness_error)?;
    }

    print_cases(profile, report, io);

    if report.count(CaseOutcome::Passed) == 0 {
        return Ok(refuse(
            io,
            &[unlocated_problem(
                "test.nothing-proved",
                format!("No case of the '{profile}' profile passed, so the run proves nothing."),
                nothing_proved_fix,
            )],
        ));
    }

    if report.count(CaseOutcome::Failed) > 0 {
        return Ok(EXIT_REFUSED);
    }

    Ok(EXIT_SUCCESS)
}

/// The problem of an app that cannot be started; any other error stops the command.
fn app_problem(error: ServerSuiteError) -> Result<CliProblem, CliError> {
    match error {
        ServerSuiteError::AppNotRun { program, source } => Ok(unlocated_problem(
            "test.app-not-run",
            format!("The app command '{program}' cannot run: {source}."),
            "Name after `--` a program the working directory can run, as `-- node --import tsx test/boot-entry.mts`.",
        )),
        ServerSuiteError::VariantAppNotServing {
            variant,
            problem,
            output,
        } => Ok(unlocated_problem(
            "test.app-not-serving",
            format!(
                "The '{variant}' app {problem}; output: {}.",
                printable_field(output.trim_end())
            ),
            &format!(
                "Make the command after `--` write `{SERVING_LINE_PREFIX}<url>` once it listens as the variant of {BOOT_VARIANT_VARIABLE}, and serve until it is stopped."
            ),
        )),
        other => Err(suite_error(other)),
    }
}

fn app_command<'run>(
    app: &'run AppCommandLine,
    working_directory: &'run Utf8Path,
) -> AppCommand<'run> {
    AppCommand {
        program: &app.program,
        arguments: &app.arguments,
        working_directory,
        start_timeout: DEFAULT_APP_TIMEOUT,
    }
}

fn cases_of(cases: &[ServerCase], profile: &SuiteProfile) -> Vec<ServerCase> {
    cases
        .iter()
        .filter(|case| case.header.runs_in_profile(profile))
        .cloned()
        .collect()
}

/// The IRs of the served apis, in `--apis` order, or the problems that refuse the contract.
fn served_irs(
    pack_contract: &PackContract,
    io: &mut dyn CliIo,
) -> Result<Result<Vec<ContractIr>, Vec<CliProblem>>, CliError> {
    let config = contract_config(&pack_contract.directory, io.cwd());
    let names = [CONTRACT_SOURCE.to_owned()];
    let compiled = compile_sources(&config, &names, &LocalBundles::new(), io)?;

    if compiled.failed {
        return Ok(Err(compiled.problems));
    }

    let mut irs = Vec::with_capacity(pack_contract.apis.len());

    for api in &pack_contract.apis {
        let Some(found) = compiled.apis.iter().find(|compiled| &compiled.api == api) else {
            let known: Vec<&str> = compiled
                .apis
                .iter()
                .map(|compiled| compiled.api.as_str())
                .collect();

            return Ok(Err(vec![unlocated_problem(
                "test.contract.unknown-api",
                format!("The contract of `--contract` has no api '{api}'."),
                &format!("Name apis it has in `--apis`: {}.", known.join(", ")),
            )]));
        };

        irs.push(found.ir.clone());
    }

    Ok(Ok(irs))
}

// The contract of `--contract` compiles as the one `path` source of a config in the working
// directory would, so its packs resolve and its diagnostics print as with `check`.
fn contract_config(directory: &Utf8Path, working_directory: &Utf8Path) -> LoadedAppConfig {
    let source = ResolvedSource::Path {
        directory: directory.to_owned(),
    };

    LoadedAppConfig {
        file: working_directory.join(CONTRACT_CONFIG_FILE),
        out_dir: working_directory.to_owned(),
        allow_local: None,
        sources: IndexMap::from([(CONTRACT_SOURCE.to_owned(), source)]),
        entries: Vec::new(),
        openapi: None,
        checks: AppChecksSettings::default(),
        diff: None,
        warnings: WarningsSettings::default(),
        root_file: None,
        written: JsonValue::Null,
    }
}

fn prepared_run<'ir>(
    options: &TestServerOptions,
    profile: &SuiteProfile,
    cases: &[ServerCase],
    served_irs: &'ir [ContractIr],
) -> Result<Result<PreparedRun<'ir>, Box<CliProblem>>, CliError> {
    let SuiteProfile::Pack(name) = profile else {
        let selected = cases_of(cases, profile);

        return Ok(Ok(PreparedRun {
            profile: profile.clone(),
            refusals: refusals_of(options, &selected),
            cases: selected,
            reader: None,
        }));
    };
    let Some((api, services)) = served_irs.split_first() else {
        return Err(InternalError::new(format!("the '{profile}' profile has no contract")).into());
    };
    let package_name = format!("@seampact/pack-{name}");
    let services: Vec<&ContractIr> = services.iter().collect();

    let suite = match PackSuite::try_new(api, &services, &package_name, cases) {
        Ok(suite) => suite,
        Err(error @ HarnessError::UnreadablePack { .. }) => {
            return Ok(Err(Box::new(unlocated_problem(
                "test.contract.pack",
                format!("The '{profile}' profile cannot run: {error}."),
                &format!(
                    "Give `--contract` the contract that applies {package_name}, and name the api that applies it first in `--apis`."
                ),
            ))));
        }
        Err(error) => return Err(harness_error(error)),
    };

    let mut refusals = refusals_of(options, &suite.cases);
    refusals.extend(suite.refusals);

    Ok(Ok(PreparedRun {
        profile: suite.profile,
        cases: suite.cases,
        refusals,
        reader: Some(suite.reader),
    }))
}

fn run_prepared(
    options: &TestServerOptions,
    server: &HttpServer<'_>,
    working_directory: &Utf8Path,
    expectations: &ConsumerExpectations,
    prepared: &PreparedRun<'_>,
) -> Result<SuiteReport, ServerSuiteError> {
    let credentials = SuiteCredentials::reference();
    let run = SuiteRun {
        base_url: server.base_url,
        target: &options.target,
        profile: &prepared.profile,
        credentials: &credentials,
        input_rule_pointers: &expectations.input_rule_pointers,
        reader: prepared.reader.as_ref(),
        refusals: &prepared.refusals,
        request_timeout: DEFAULT_REQUEST_TIMEOUT,
    };

    match server.variant_app {
        Some(app) => {
            run_suite_with_variant_apps(&run, &prepared.cases, &app_command(app, working_directory))
        }
        None => run_suite(&run, &prepared.cases),
    }
}

// The cases this run cannot send, by id: those reaching an api the server does not serve, and
// those of a variant app when the run has no command to start one.
fn refusals_of(options: &TestServerOptions, cases: &[ServerCase]) -> BTreeMap<String, String> {
    let mut refusals = BTreeMap::new();
    let starts_variant_apps = matches!(
        &options.server_run,
        ServerRun::Http {
            variant_app: Some(_),
            ..
        }
    );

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
        let variant = variant_app_of(id).filter(|_| !starts_variant_apps);

        if !unserved.is_empty() {
            refusals.insert(
                id.clone(),
                format!(
                    "the case reaches {}, which the app does not serve",
                    unserved.join(", ")
                ),
            );
        } else if let Some(variant) = variant {
            refusals.insert(
                id.clone(),
                format!(
                    "runs on the '{}' app; name the command that starts it after `--`",
                    variant.as_str()
                ),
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

    use crate::{EXIT_REFUSED, EXIT_USAGE, ProcessIo, run_command};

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

        for extra in [
            &["--contract", "contract"][..],
            &["--profile", "pack:hal", "--apis", "tasks"],
            &["--profile", "pack:hal", "--contract", "contract"],
        ] {
            let line: Vec<&str> = ["test", "server"]
                .into_iter()
                .chain(complete)
                .chain(extra.iter().copied())
                .collect();

            assert_eq!(exit_code_of(&line), EXIT_USAGE, "options {extra:?}");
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

    #[test]
    fn a_contract_the_pack_profile_cannot_read_is_refused_before_any_request() {
        let contract = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/golden/pack-hal/contract"
        );

        for (profile, apis) in [("pack:laravel", "tasks"), ("pack:hal", "tasks,unknown")] {
            let line = [
                "test",
                "server",
                "--target",
                "hono",
                "--base-url",
                "http://127.0.0.1:1",
                "--contract",
                contract,
                "--profile",
                profile,
                "--apis",
                apis,
            ];

            assert_eq!(exit_code_of(&line), EXIT_REFUSED, "{profile} {apis}");
        }
    }

    #[test]
    fn a_boot_line_with_no_command_or_with_what_it_does_not_read_is_a_usage_error() {
        for extra in [
            &[][..],
            &["--"],
            &["--profile", "default", "--", "app"],
            &["--base-url", "http://a", "--", "app"],
            &["--apis", "tasks", "--", "app"],
        ] {
            let line: Vec<&str> = ["test", "server", "--target", "h", "--profile", "boot"]
                .into_iter()
                .chain(extra.iter().copied())
                .collect();

            assert_eq!(exit_code_of(&line), EXIT_USAGE, "options {extra:?}");
        }
    }

    #[test]
    fn the_report_names_the_reason_of_the_expectations_file() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("expectations.json");
        std::fs::write(&file, r#"{"refusals":{"input-rules":"not here"}}"#).unwrap();
        let line = [
            "test",
            "server",
            "--target",
            "hono",
            "--base-url",
            "http://127.0.0.1:1",
            "--profile",
            "default",
            "--expectations",
            file.to_str().unwrap(),
            "--report-dir",
            directory.path().to_str().unwrap(),
        ];

        assert_eq!(exit_code_of(&line), EXIT_REFUSED);

        let report =
            std::fs::read_to_string(directory.path().join("http-suite-default.json")).unwrap();

        assert!(report.contains(r#""reason": "not here""#), "{report}");
    }

    #[test]
    fn a_boot_run_proves_nothing_or_cannot_start_its_app() {
        for command in [&["seampact-no-such-app"][..], &["cargo", "--list-nothing"]] {
            let line: Vec<&str> = ["test", "server", "--target", "h", "--profile", "boot", "--"]
                .into_iter()
                .chain(command.iter().copied())
                .collect();

            assert_eq!(exit_code_of(&line), EXIT_REFUSED, "command {command:?}");
        }
    }
}
