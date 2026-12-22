//! The report of one suite run: every case with its outcome, and the outcome of every checklist
//! id the cases prove, which the checklist script reads.

use std::collections::BTreeMap;
use std::fs;

use camino::Utf8Path;
use seampact_json::{JsonNumber, JsonObject, JsonValue, indented_json};

use crate::case_header::CaseHeader;
use crate::harness_error::HarnessError;
use crate::suite_profile::SuiteProfile;
use crate::target_variant::base_target_of;

/// The format id the checklist script reads.
const SUITE_REPORT_FORMAT: &str = "seampact-http-suite-report/1";

/// A checklist id a whole profile proves rather than one case, with the targets it is proved for;
/// no target is every target.
type ProfileCheck = (&'static str, &'static [&'static str]);

const DEFAULT_PROFILE_CHECKS: &[ProfileCheck] = &[
    ("CHK-070", &["nestjs", "fastify"]),
    ("CHK-074", &[]),
    ("CHK-079", &["spring-boot"]),
    ("CHK-081", &["nestjs"]),
    ("CHK-082", &["adonis", "express"]),
    ("CHK-084", &["symfony"]),
];
const BOOT_PROFILE_CHECKS: &[ProfileCheck] = &[
    ("CHK-074", &[]),
    ("CHK-082", &["adonis", "express"]),
    ("CHK-083", &["laravel"]),
    ("CHK-084", &["symfony"]),
    ("CHK-184", &["fastapi"]),
    ("CHK-185", &["drf"]),
    ("CHK-186", &["ninja"]),
];
const HAND_WRITTEN_PROFILE_CHECKS: &[ProfileCheck] = &[("CHK-098", &[])];

/// Whether a case passed, failed or was not sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseOutcome {
    /// Every step answered as expected.
    Passed,
    /// A step did not.
    Failed,
    /// The run did not send the case, for the reason the report names.
    Refused,
}

impl CaseOutcome {
    /// The text the report writes.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Refused => "refused",
        }
    }
}

/// One case of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseResult {
    id: String,
    title: String,
    checks: Vec<String>,
    failures: Vec<String>,
    /// Why the case was refused.
    reason: Option<String>,
}

impl CaseResult {
    /// The result of a case that ran: failed when a step left a failure, each prefixed with the
    /// step it was found in.
    #[must_use]
    pub fn ran(header: &CaseHeader, report_target: &str, failures: Vec<String>) -> Self {
        Self {
            id: header.id.clone(),
            title: header.title.clone(),
            checks: header
                .checks
                .iter()
                .filter(|check| check.counts_for(report_target))
                .map(|check| check.id.clone())
                .collect(),
            failures,
            reason: None,
        }
    }

    /// The result of a case the run did not send.
    #[must_use]
    pub fn refused(header: &CaseHeader, report_target: &str, reason: String) -> Self {
        Self {
            reason: Some(reason),
            ..Self::ran(header, report_target, Vec::new())
        }
    }

    /// The case id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether the case passed, failed or was refused.
    #[must_use]
    pub fn outcome(&self) -> CaseOutcome {
        if self.reason.is_some() {
            CaseOutcome::Refused
        } else if self.failures.is_empty() {
            CaseOutcome::Passed
        } else {
            CaseOutcome::Failed
        }
    }

    /// Each mismatch of a failed case.
    #[must_use]
    pub fn failures(&self) -> &[String] {
        &self.failures
    }

    fn to_json(&self) -> JsonValue {
        let mut members = JsonObject::new();
        members.insert("id".to_owned(), JsonValue::text(&self.id));
        members.insert("title".to_owned(), JsonValue::text(&self.title));
        members.insert("checks".to_owned(), texts(&self.checks));
        members.insert(
            "outcome".to_owned(),
            JsonValue::text(self.outcome().as_str()),
        );
        members.insert("failures".to_owned(), texts(&self.failures));

        if let Some(reason) = &self.reason {
            members.insert("reason".to_owned(), JsonValue::text(reason));
        }

        JsonValue::Object(members)
    }
}

/// The report of a run of one server target in one profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiteReport {
    target: String,
    profile: SuiteProfile,
    cases: Vec<CaseResult>,
}

impl SuiteReport {
    /// The report of the `cases` run against `target`.
    #[must_use]
    pub fn new(target: String, profile: SuiteProfile, cases: Vec<CaseResult>) -> Self {
        Self {
            target,
            profile,
            cases,
        }
    }

    /// The cases, in run order.
    #[must_use]
    pub fn cases(&self) -> &[CaseResult] {
        &self.cases
    }

    /// How many cases have `outcome`.
    #[must_use]
    pub fn count(&self, outcome: CaseOutcome) -> usize {
        self.cases
            .iter()
            .filter(|case| case.outcome() == outcome)
            .count()
    }

    /// The report as JSON, with the members and order the checklist script reads.
    #[must_use]
    pub fn to_json(&self) -> JsonValue {
        let mut summary = JsonObject::new();

        for outcome in [
            CaseOutcome::Passed,
            CaseOutcome::Failed,
            CaseOutcome::Refused,
        ] {
            let count = i64::try_from(self.count(outcome)).unwrap_or(i64::MAX);

            summary.insert(
                outcome.as_str().to_owned(),
                JsonValue::Number(JsonNumber::from_i64(count)),
            );
        }

        let mut report = JsonObject::new();
        report.insert("format".to_owned(), JsonValue::text(SUITE_REPORT_FORMAT));
        report.insert("target".to_owned(), JsonValue::text(&self.target));
        report.insert(
            "profile".to_owned(),
            JsonValue::text(&self.profile.to_string()),
        );
        report.insert("summary".to_owned(), JsonValue::Object(summary));
        report.insert(
            "cases".to_owned(),
            JsonValue::Array(self.cases.iter().map(CaseResult::to_json).collect()),
        );
        report.insert("checks".to_owned(), self.check_results());

        JsonValue::Object(report)
    }

    /// Writes the report to `file`, creating its directories.
    ///
    /// # Errors
    ///
    /// The directories or the file cannot be written.
    pub fn write(&self, file: &Utf8Path) -> Result<(), HarnessError> {
        let not_written = |source| HarnessError::ReportNotWritten {
            path: file.to_owned(),
            source,
        };

        if let Some(directory) = file.parent().filter(|path| !path.as_str().is_empty()) {
            fs::create_dir_all(directory).map_err(not_written)?;
        }

        fs::write(file, indented_json(&self.to_json())).map_err(not_written)
    }

    /// A checklist id fails when one of its cases fails, passes when all pass, and is refused
    /// otherwise.
    fn check_results(&self) -> JsonValue {
        let mut cases_by_check: BTreeMap<&str, Vec<&CaseResult>> = BTreeMap::new();

        for case in &self.cases {
            for check in &case.checks {
                cases_by_check.entry(check).or_default().push(case);
            }
        }

        if !self.cases.is_empty() {
            for check in self.profile_checks() {
                cases_by_check.insert(check, self.cases.iter().collect());
            }
        }

        let results = cases_by_check
            .into_iter()
            .map(|(check, cases)| (check.to_owned(), check_result(&cases)))
            .collect();

        JsonValue::Object(results)
    }

    /// The ids the profile as a whole proves for the target.
    fn profile_checks(&self) -> impl Iterator<Item = &'static str> {
        let checks = match self.profile {
            SuiteProfile::Default => DEFAULT_PROFILE_CHECKS,
            SuiteProfile::Boot => BOOT_PROFILE_CHECKS,
            SuiteProfile::HandWritten => HAND_WRITTEN_PROFILE_CHECKS,
            SuiteProfile::Pack(_) | SuiteProfile::Adapter(_) => &[],
        };

        let target = base_target_of(&self.target);

        checks
            .iter()
            .filter(move |(_, targets)| targets.is_empty() || targets.contains(&target))
            .map(|(id, _)| *id)
    }
}

fn check_result(cases: &[&CaseResult]) -> JsonValue {
    let outcomes: Vec<CaseOutcome> = cases.iter().map(|case| case.outcome()).collect();
    let outcome = if outcomes.contains(&CaseOutcome::Failed) {
        CaseOutcome::Failed
    } else if outcomes
        .iter()
        .all(|outcome| *outcome == CaseOutcome::Passed)
    {
        CaseOutcome::Passed
    } else {
        CaseOutcome::Refused
    };

    let mut result = JsonObject::new();
    result.insert("outcome".to_owned(), JsonValue::text(outcome.as_str()));
    result.insert(
        "cases".to_owned(),
        JsonValue::Array(cases.iter().map(|case| JsonValue::text(&case.id)).collect()),
    );

    JsonValue::Object(result)
}

fn texts(values: &[String]) -> JsonValue {
    JsonValue::Array(values.iter().map(|text| JsonValue::text(text)).collect())
}
