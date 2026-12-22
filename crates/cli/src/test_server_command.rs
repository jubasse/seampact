//! `seampact test server`: sends the server conformance cases to a running server.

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
    ContractPathReader, DEFAULT_REQUEST_TIMEOUT, PackSuite, ServerCase, ServerSuiteError,
    SuiteCredentials, SuiteRun, report_file_of, run_suite, shipped_cases,
};

use crate::{CliError, EXIT_REFUSED, EXIT_SUCCESS, refuse};

/// The cases that run on a sample app started with a boot variant, with the variant.
const VARIANT_APP_CASES: [(&str, &str); 1] =
    [("mount-mismatch-refused-at-first-request", "mount-mismatch")];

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
    /// Given exactly when a profile is a pack's.
    pub(crate) pack_contract: Option<PackContract>,
}

/// One profile ready to send: its cases, the ones it refuses and how it reads the answers.
struct PreparedRun<'ir> {
    profile: SuiteProfile,
    cases: Vec<ServerCase>,
    refusals: BTreeMap<String, String>,
    reader: Option<ContractPathReader<'ir>>,
}

/// Runs each profile against the server and answers the exit code: refused when a case fails, a
/// profile passes none or the contract of a pack profile cannot be read.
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
    let served_irs = match &options.pack_contract {
        Some(pack_contract) => match served_irs(pack_contract, io)? {
            Ok(irs) => irs,
            Err(problems) => return Ok(refuse(io, &problems)),
        },
        None => Vec::new(),
    };

    // Every profile is prepared before any request, so a contract a pack cannot read sends none.
    let mut prepared = Vec::with_capacity(options.profiles.len());

    for profile in &options.profiles {
        match prepared_run(options, profile, &cases, &served_irs)? {
            Ok(run) => prepared.push(run),
            Err(problem) => return Ok(refuse(io, &[*problem])),
        }
    }

    let mut exit_code = EXIT_SUCCESS;

    for run in &prepared {
        let profile = &run.profile;
        let report = run_prepared(options, run)?;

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
        let selected: Vec<ServerCase> = cases
            .iter()
            .filter(|case| case.header.runs_in_profile(profile))
            .cloned()
            .collect();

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
    prepared: &PreparedRun<'_>,
) -> Result<SuiteReport, CliError> {
    let credentials = SuiteCredentials::reference();
    let run = SuiteRun {
        base_url: &options.base_url,
        target: &options.target,
        profile: &prepared.profile,
        credentials: &credentials,
        reader: prepared.reader.as_ref(),
        refusals: &prepared.refusals,
        request_timeout: DEFAULT_REQUEST_TIMEOUT,
    };

    run_suite(&run, &prepared.cases).map_err(suite_error)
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
}
