//! Runs the cases of one profile against a server and answers the report.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::Duration;

use seampact_test_harness::{CaseResult, Placeholders, SuiteProfile, SuiteReport};

use crate::case_run::CaseRun;
use crate::contract_path_reader::ContractPathReader;
use crate::http_target::HttpTarget;
use crate::input_rule_pointers::InputRulePointers;
use crate::server_case::{CaseBody, ServerCase};
use crate::server_suite_error::ServerSuiteError;
use crate::suite_credentials::SuiteCredentials;

/// How long a request may take, and a waited-for hook call may take to show.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// What a run sends its cases to and how it reads the answers.
#[derive(Debug)]
pub struct SuiteRun<'run> {
    /// The URL the sample app serves at.
    pub base_url: &'run str,
    /// The server target the sample app was built with, as the report names it.
    pub target: &'run str,
    /// The profile of the run.
    pub profile: &'run SuiteProfile,
    /// The credentials the sample app's hooks honour.
    pub credentials: &'run SuiteCredentials,
    /// Where the `input-rules` case's app rules point.
    pub input_rule_pointers: &'run InputRulePointers,
    /// A pack profile's reader, which the `default` cases read their responses through.
    pub reader: Option<&'run ContractPathReader<'run>>,
    /// Cases the sample app does not run, by case id, with the reason the report names.
    pub refusals: &'run BTreeMap<String, String>,
    /// The time a request may take.
    pub request_timeout: Duration,
}

/// Runs `cases` in order; a case that is refused or applies to other targets is not sent.
///
/// # Errors
///
/// The profile is `boot`, a case does not run in it, the reader does not suit it or a refusal
/// names a case the run does not hold.
pub fn run_suite(
    run: &SuiteRun<'_>,
    cases: &[ServerCase],
) -> Result<SuiteReport, ServerSuiteError> {
    check_run(run, cases)?;

    let target = HttpTarget::new(run.base_url, run.request_timeout);
    let mut variables = run.credentials.variables();
    variables.extend(run.input_rule_pointers.variables());

    let variables = variables;
    let results = cases
        .iter()
        .map(|case| {
            if let Some(reason) = refusal_of(case, run.refusals, run.target) {
                return Ok(CaseResult::refused(&case.header, run.target, reason));
            }

            // The foreign case check refused a boot case before.
            let CaseBody::Http(http_case) = &case.body else {
                return Err(ServerSuiteError::BootProfile);
            };
            let case_run = CaseRun {
                target: &target,
                request_timeout: run.request_timeout,
                scope: Mutex::new(Placeholders::new(variables.clone())),
                reader: run
                    .reader
                    .filter(|_| case.header.profiles.contains(&SuiteProfile::Default)),
            };

            Ok(CaseResult::ran(
                &case.header,
                run.target,
                case_run.run(http_case),
            ))
        })
        .collect::<Result<Vec<_>, ServerSuiteError>>()?;

    Ok(SuiteReport::new(
        run.target.to_owned(),
        run.profile.clone(),
        results,
    ))
}

fn check_run(run: &SuiteRun<'_>, cases: &[ServerCase]) -> Result<(), ServerSuiteError> {
    let profile = run.profile;

    if *profile == SuiteProfile::Boot {
        return Err(ServerSuiteError::BootProfile);
    }

    check_case_profiles(cases, profile)?;

    match (profile, run.reader) {
        (SuiteProfile::Pack(_), None) => {
            return Err(ServerSuiteError::ReaderMissing {
                profile: profile.clone(),
            });
        }
        (SuiteProfile::Pack(_), Some(_)) | (_, None) => {}
        (_, Some(_)) => {
            return Err(ServerSuiteError::ReaderMisplaced {
                profile: profile.clone(),
            });
        }
    }

    check_refused_cases(run.refusals, cases)
}

pub(crate) fn check_case_profiles(
    cases: &[ServerCase],
    profile: &SuiteProfile,
) -> Result<(), ServerSuiteError> {
    let foreign: Vec<String> = cases
        .iter()
        .filter(|case| !case.header.runs_in_profile(profile))
        .map(|case| case.header.id.clone())
        .collect();

    if !foreign.is_empty() {
        return Err(ServerSuiteError::ForeignCases {
            ids: foreign,
            profile: profile.clone(),
        });
    }

    Ok(())
}

pub(crate) fn check_refused_cases<'case>(
    refusals: &BTreeMap<String, String>,
    cases: impl IntoIterator<Item = &'case ServerCase>,
) -> Result<(), ServerSuiteError> {
    let ids: BTreeSet<&str> = cases
        .into_iter()
        .map(|case| case.header.id.as_str())
        .collect();
    let unknown: Vec<String> = refusals
        .keys()
        .filter(|id| !ids.contains(id.as_str()))
        .cloned()
        .collect();

    if !unknown.is_empty() {
        return Err(ServerSuiteError::UnknownRefusals { ids: unknown });
    }

    Ok(())
}

/// Why the run leaves `case` out: its own refusal, or the targets the case applies to.
pub(crate) fn refusal_of(
    case: &ServerCase,
    refusals: &BTreeMap<String, String>,
    target: &str,
) -> Option<String> {
    refusals
        .get(&case.header.id)
        .cloned()
        .or_else(|| case.header.outside_targets_reason(target))
}
