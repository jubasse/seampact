//! One server case file: the shared header and what the server suite does with it.

use seampact_json::{JsonObject, JsonReadError, JsonValue};
use seampact_test_harness::{CaseHeader, HarnessError, SuiteProfile, array_at};

use crate::boot_expectation::BootExpectation;
use crate::case_step::CaseStep;
use crate::member_checks::refusal;
use crate::recorded_hook_call::RecordedHookCall;
use crate::sample_app_script::SampleAppScript;

/// The members beside the header, in the order an "unknown member" message lists them.
const BODY_MEMBERS: [&str; 4] = ["script", "steps", "hookCalls", "boot"];
/// The members a boot case has `boot` in place of.
const HTTP_CASE_MEMBERS: [&str; 4] = ["apis", "script", "steps", "hookCalls"];

/// A case: its header and its body.
#[derive(Debug, Clone)]
pub struct ServerCase {
    /// The header both suites read.
    pub header: CaseHeader,
    /// What the run does with the case.
    pub body: CaseBody,
}

/// The body of a case.
#[derive(Debug, Clone)]
pub enum CaseBody {
    /// Requests sent to a running server.
    Http(HttpCase),
    /// A start of the sample app, in the `boot` profile only.
    Boot(BootExpectation),
}

/// A case that sends requests.
#[derive(Debug, Clone)]
pub struct HttpCase {
    /// Loaded before the first step, so every case starts from the doubles' own answers.
    pub script: SampleAppScript,
    /// The steps; never empty.
    pub steps: Vec<CaseStep>,
    /// The exact list of hook calls recorded once every step has run; `None` to check none.
    pub hook_calls: Option<Vec<RecordedHookCall>>,
}

impl ServerCase {
    /// Reads a parsed case file; `case_source` names it in errors.
    ///
    /// # Errors
    ///
    /// Any member breaks the case format or is unknown.
    pub fn read(value: &JsonValue, case_source: &str) -> Result<Self, HarnessError> {
        let (header, case) = CaseHeader::read(value, case_source, &BODY_MEMBERS)?;
        let body = CaseBody::read(&header, case).map_err(|fault| HarnessError::Case {
            case_source: case_source.to_owned(),
            fault,
        })?;

        Ok(Self { header, body })
    }
}

impl CaseBody {
    fn read(header: &CaseHeader, case: &JsonObject) -> Result<Self, JsonReadError> {
        if header.profiles.contains(&SuiteProfile::Boot) {
            return read_boot(header, case).map(Self::Boot);
        }

        if case.contains_key("boot") {
            return Err(refusal(
                "/boot",
                "a case with `boot` runs in the `boot` profile only",
            ));
        }

        HttpCase::read(case).map(Self::Http)
    }
}

// The boot profile starts the sample app and sends no request, so a boot case is in no other.
fn read_boot(header: &CaseHeader, case: &JsonObject) -> Result<BootExpectation, JsonReadError> {
    if header.profiles.len() > 1 {
        return Err(refusal(
            "/profiles",
            "a boot case runs in the `boot` profile only",
        ));
    }

    if let Some(member) = HTTP_CASE_MEMBERS
        .iter()
        .find(|member| case.contains_key(member))
    {
        let reason = format!("a boot case holds `boot` in place of `{member}`");

        return Err(refusal(&format!("/{member}"), reason));
    }

    BootExpectation::read(case.get("boot"))
}

impl HttpCase {
    fn read(case: &JsonObject) -> Result<Self, JsonReadError> {
        let steps = array_at(case.get("steps"), "/steps")?
            .iter()
            .enumerate()
            .map(|(index, step)| CaseStep::read(step, &format!("/steps/{index}")))
            .collect::<Result<Vec<_>, _>>()?;

        if steps.is_empty() {
            return Err(refusal("/steps", "a case has at least one step"));
        }

        let script = match case.get("script") {
            Some(script) => SampleAppScript::read(Some(script), "/script")?,
            None => SampleAppScript::default(),
        };
        let hook_calls = case
            .get("hookCalls")
            .map(|calls| {
                array_at(Some(calls), "/hookCalls")?
                    .iter()
                    .enumerate()
                    .map(|(index, call)| {
                        RecordedHookCall::read(call, &format!("/hookCalls/{index}"))
                    })
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?;

        Ok(Self {
            script,
            steps,
            hook_calls,
        })
    }
}
