//! The command lines of `gate` and `oracle`, the tasks that link the compiler.

use std::process::ExitCode;
use std::time::Duration;

use seampact_oracle::{ExpectedFilesUse, FixtureGlob, OracleError, Tool};

use crate::gate::{self, GateMode};
use crate::gate_steps::print_reports;
use crate::outcome::StepOutcome;
use crate::{bless, gate_stamp, oracle, usage_error};

/// The flag that leaves out the build and test steps once a read-only step fails.
const FAIL_FAST_FLAG: &str = "--fail-fast";

/// The flag that compares one pass half alone.
const HALF_FLAG: &str = "--half";

/// The flag that runs one tool alone.
const TOOL_FLAG: &str = "--tool";

/// The flag that sets the seconds one fixture may take.
const TIME_LIMIT_FLAG: &str = "--time-limit";

/// The flag that makes the outputs of the run the expected files.
const BLESS_FLAG: &str = "--bless";

/// The flag that lists every failing file of a failing fixture, not the first mismatch only.
const ALL_MISMATCHES_FLAG: &str = "--all-mismatches";

/// Runs `gate <arguments>`.
pub fn run_gate_command(workspace_root: &camino::Utf8Path, arguments: &[String]) -> ExitCode {
    match gate_mode(arguments) {
        Some(mode) => gate_task(workspace_root, mode),
        None => usage_error(None),
    }
}

/// Runs `oracle <arguments>`.
pub fn run_oracle_command(
    workspace_root: &camino::Utf8Path,
    arguments: &[String],
) -> anyhow::Result<ExitCode> {
    match oracle_request(arguments) {
        Some(request) => oracle_task(workspace_root, &request),
        None => Ok(usage_error(None)),
    }
}

/// The mode of `gate [--fail-fast]`, or `None` when the arguments are not that.
fn gate_mode(arguments: &[String]) -> Option<GateMode> {
    match arguments {
        [] => Some(GateMode::Full),
        [flag] if flag == FAIL_FAST_FLAG => Some(GateMode::FailFast),
        _ => None,
    }
}

fn gate_task(workspace_root: &camino::Utf8Path, mode: GateMode) -> ExitCode {
    gate_stamp::clear_gate_stamp(workspace_root);

    let reports = gate::run_gate(workspace_root, mode);

    print_reports(&reports);

    // A step left out only follows a failure, but the stamp still needs every step to have passed.
    if reports
        .iter()
        .any(|report| !matches!(report.outcome, StepOutcome::Passed { .. }))
    {
        return ExitCode::FAILURE;
    }

    gate_stamp::write_gate_stamp(workspace_root);

    ExitCode::SUCCESS
}

/// How one oracle run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OracleEnding {
    Passed,
    Failed,
    /// The request selects nothing or names something unknown.
    Refused,
}

impl OracleEnding {
    fn exit_code(self) -> ExitCode {
        match self {
            Self::Passed => ExitCode::SUCCESS,
            Self::Failed => ExitCode::FAILURE,
            Self::Refused => usage_error(None),
        }
    }
}

fn oracle_task(
    workspace_root: &camino::Utf8Path,
    request: &oracle::OracleRequest,
) -> anyhow::Result<ExitCode> {
    Ok(oracle_run(workspace_root, request)?.exit_code())
}

fn oracle_run(
    workspace_root: &camino::Utf8Path,
    request: &oracle::OracleRequest,
) -> anyhow::Result<OracleEnding> {
    if request.selection.expected_files == ExpectedFilesUse::Bless {
        return bless_run(workspace_root, request);
    }

    match oracle::run_oracle_task(workspace_root, request) {
        Ok(verdict) => {
            println!("{verdict}");

            if request.listing == oracle::MismatchListing::EveryFile {
                print!("{}", verdict.failing_files_listing());
            }

            Ok(if verdict.passed() {
                OracleEnding::Passed
            } else {
                OracleEnding::Failed
            })
        }
        Err(error) if error.is_usage() => Ok(refused(&error)),
        Err(error) => Err(error.into()),
    }
}

/// An oracle run that blesses, run again until it changes nothing.
fn bless_run(
    workspace_root: &camino::Utf8Path,
    request: &oracle::OracleRequest,
) -> anyhow::Result<OracleEnding> {
    bless::refuse_uncommitted_expected_files(workspace_root)?;

    let ending = bless::bless_until_settled(|| {
        let verdict = oracle::run_oracle_task(workspace_root, request)?;

        println!("{verdict}");

        Ok(verdict)
    });
    let ending = match ending {
        Ok(ending) => ending,
        Err(error) => {
            return match error.downcast_ref::<OracleError>() {
                Some(usage) if usage.is_usage() => Ok(refused(usage)),
                _ => Err(error),
            };
        }
    };

    println!("{}", bless::ending_lines(workspace_root, ending)?);

    Ok(match ending {
        bless::BlessEnding::Settled { .. } => OracleEnding::Passed,
        bless::BlessEnding::NotPassing
        | bless::BlessEnding::Looped { .. }
        | bless::BlessEnding::NotSettled { .. } => {
            OracleEnding::Failed
        }
    })
}

fn refused(usage_problem: &OracleError) -> OracleEnding {
    eprintln!("xtask: {usage_problem}");

    OracleEnding::Refused
}

/// Runs `oracle` once per argument list of `runs`, every one whatever the others answer; an
/// argument list `oracle` does not take refuses all of them before the first run.
pub fn run_oracle_runs(
    workspace_root: &camino::Utf8Path,
    runs: &[Vec<String>],
) -> anyhow::Result<ExitCode> {
    let mut requests = Vec::with_capacity(runs.len());

    for arguments in runs {
        let Some(request) = oracle_request(arguments) else {
            let problem = format!("oracle does not take `{}`", arguments.join(" "));

            return Ok(usage_error(Some(&problem)));
        };

        requests.push(request);
    }

    let mut endings = Vec::with_capacity(requests.len());

    for request in &requests {
        endings.push(oracle_run(workspace_root, request)?);
    }

    // The worst ending speaks for the runs.
    let worst = [OracleEnding::Refused, OracleEnding::Failed]
        .into_iter()
        .find(|ending| endings.contains(ending))
        .unwrap_or(OracleEnding::Passed);

    Ok(worst.exit_code())
}

/// The request of `oracle [<glob>] [--half <name> | --tool <name>] [--time-limit <seconds>]
/// [--all-mismatches]`, or of `oracle --bless [<glob>] [--tool <name>] [--time-limit <seconds>]`;
/// `None` when the arguments are not one of these.
fn oracle_request(arguments: &[String]) -> Option<oracle::OracleRequest> {
    let mut selection = oracle::default_selection();
    let mut tool = None;
    let mut listing = oracle::MismatchListing::FirstOnly;
    let mut remaining = arguments.iter();

    while let Some(argument) = remaining.next() {
        if argument == TIME_LIMIT_FLAG {
            let seconds: u64 = remaining.next()?.parse().ok()?;

            selection.fixture_time_limit = Some(Duration::from_secs(seconds));

            continue;
        }

        if argument == BLESS_FLAG {
            selection.expected_files = ExpectedFilesUse::Bless;

            continue;
        }

        if argument == ALL_MISMATCHES_FLAG {
            listing = oracle::MismatchListing::EveryFile;

            continue;
        }

        if argument == TOOL_FLAG {
            let named = Tool::from_name(remaining.next()?)?;

            if tool.replace(named).is_some() || selection.half.is_some() {
                return None;
            }

            continue;
        }

        if argument == HALF_FLAG {
            let half = remaining.next()?;

            if selection.half.replace(half.clone()).is_some() || tool.is_some() {
                return None;
            }

            continue;
        }

        if argument.starts_with("--") || selection.fixture_glob.is_some() {
            return None;
        }

        selection.fixture_glob = Some(FixtureGlob::new(argument));
    }

    // A bless compares nothing and writes whole cases: neither one half nor a listing applies.
    let blesses = selection.expected_files == ExpectedFilesUse::Bless;

    if blesses && (selection.half.is_some() || listing == oracle::MismatchListing::EveryFile) {
        return None;
    }

    Some(oracle::OracleRequest {
        selection,
        tool,
        listing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_gate_takes_only_the_fail_fast_flag() {
        assert_eq!(gate_mode(&[]), Some(GateMode::Full));
        assert_eq!(
            gate_mode(&arguments("--fail-fast")),
            Some(GateMode::FailFast)
        );
        assert_eq!(gate_mode(&arguments("--fast")), None);
        assert_eq!(gate_mode(&arguments("--fail-fast extra")), None);
    }

    #[test]
    fn the_oracle_takes_one_glob_and_one_half_in_any_order() {
        let selection = oracle_request(&arguments("--half tree.nodes golden/*"))
            .unwrap()
            .selection;

        assert_eq!(selection.half.as_deref(), Some("tree.nodes"));
        assert_eq!(selection.fixture_glob, Some(FixtureGlob::new("golden/*")));
        assert!(oracle_request(&[]).is_some());
    }

    #[test]
    fn the_time_limit_defaults_to_two_minutes_and_a_flag_changes_it() {
        let default = oracle_request(&[]).unwrap().selection;
        let changed = oracle_request(&arguments("--time-limit 30"))
            .unwrap()
            .selection;

        assert_eq!(default.fixture_time_limit, Some(Duration::from_secs(120)));
        assert_eq!(changed.fixture_time_limit, Some(Duration::from_secs(30)));
    }

    #[test]
    fn a_time_limit_that_is_not_a_number_of_seconds_is_refused() {
        for refused in ["--time-limit", "--time-limit soon", "--time-limit -1"] {
            assert!(oracle_request(&arguments(refused)).is_none(), "{refused}");
        }
    }

    #[test]
    fn two_globs_a_half_without_a_name_and_an_unknown_flag_are_refused() {
        for refused in ["a b", "--half", "--half a --half b", "--all"] {
            assert!(oracle_request(&arguments(refused)).is_none(), "{refused}");
        }
    }

    #[test]
    fn the_oracle_blesses_only_when_asked_and_never_one_half_or_with_a_listing() {
        let default = oracle_request(&[]).unwrap().selection;
        let asked = oracle_request(&arguments("golden/* --bless"))
            .unwrap()
            .selection;

        assert_eq!(default.expected_files, ExpectedFilesUse::Compare);
        assert_eq!(asked.expected_files, ExpectedFilesUse::Bless);
        assert_eq!(asked.fixture_glob, Some(FixtureGlob::new("golden/*")));

        for refused in ["--bless --half tree.nodes", "--bless --all-mismatches"] {
            assert!(oracle_request(&arguments(refused)).is_none(), "{refused}");
        }
    }

    #[test]
    fn the_oracle_lists_every_failing_file_only_when_asked() {
        let default = oracle_request(&[]).unwrap();
        let asked = oracle_request(&arguments("golden/* --all-mismatches")).unwrap();

        assert_eq!(default.listing, oracle::MismatchListing::FirstOnly);
        assert_eq!(asked.listing, oracle::MismatchListing::EveryFile);
    }

    #[test]
    fn the_oracle_takes_one_known_tool_never_beside_a_half() {
        let request = oracle_request(&arguments("cli/** --tool cli-config")).unwrap();

        assert_eq!(request.tool, Some(Tool::CliConfig));
        assert_eq!(
            request.selection.fixture_glob,
            Some(FixtureGlob::new("cli/**"))
        );

        for refused in [
            "--tool",
            "--tool compiler",
            "--tool cli --tool lint",
            "--tool cli --half tree.nodes",
            "--half tree.nodes --tool cli",
        ] {
            assert!(oracle_request(&arguments(refused)).is_none(), "{refused}");
        }
    }
}
