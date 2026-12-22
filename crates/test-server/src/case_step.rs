//! A step of a case: a request and its expectation, or a script load.

use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{object_at, string_at};

use crate::capture::{Capture, read_captures};
use crate::member_checks::refusal;
use crate::recorded_hook_call::RecordedHookCall;
use crate::sample_app_script::SampleAppScript;
use crate::step_expectation::StepExpectation;
use crate::step_request::StepRequest;

const STEP_MEMBERS: [&str; 6] = [
    "title",
    "waitForHookCall",
    "request",
    "background",
    "capture",
    "expect",
];
const SCRIPT_STEP_MEMBERS: [&str; 2] = ["title", "script"];

/// One step.
#[derive(Debug, Clone)]
pub enum CaseStep {
    /// A request and what its response must show.
    Request(Box<RequestStep>),
    /// A script load, which empties the recorded calls and log lines.
    Script(ScriptStep),
}

/// A request and its expectation.
#[derive(Debug, Clone)]
pub struct RequestStep {
    /// What the step does.
    pub title: Option<String>,
    /// The request is held until the sample app has recorded this call.
    pub wait_for_hook_call: Option<RecordedHookCall>,
    /// The request.
    pub request: StepRequest,
    /// When the response is checked.
    pub timing: StepTiming,
    /// What the response must show.
    pub expect: StepExpectation,
}

/// When the response of a step is checked.
#[derive(Debug, Clone)]
pub enum StepTiming {
    /// Before the next step, after the captures are read from the response.
    InOrder {
        /// The values taken from the response.
        captures: Vec<Capture>,
    },
    /// Once every step has run, so it captures nothing.
    Background,
}

/// Another script, loaded so the next steps meet the doubles' new answers.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptStep {
    /// What the step does.
    pub title: Option<String>,
    /// The script.
    pub script: SampleAppScript,
}

impl CaseStep {
    pub(crate) fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        if matches!(value, JsonValue::Object(step) if step.contains_key("script")) {
            return ScriptStep::read(value, pointer).map(Self::Script);
        }

        RequestStep::read(value, pointer).map(|step| Self::Request(Box::new(step)))
    }
}

impl RequestStep {
    fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let step = object_at(Some(value), pointer, Some(&STEP_MEMBERS))?;
        let in_background = match step.get("background") {
            None => false,
            Some(JsonValue::Bool(true)) => true,
            Some(_) => {
                return Err(refusal(
                    &format!("{pointer}/background"),
                    "`background` is `true`; leave it out otherwise",
                ));
            }
        };

        if in_background && step.contains_key("capture") {
            return Err(refusal(
                &format!("{pointer}/capture"),
                "a background step captures nothing: its response comes after the later steps",
            ));
        }

        let title = read_title(step.get("title"), pointer)?;
        let wait_for_hook_call = step
            .get("waitForHookCall")
            .map(|call| RecordedHookCall::read(call, &format!("{pointer}/waitForHookCall")))
            .transpose()?;
        let request = StepRequest::read(step.get("request"), &format!("{pointer}/request"))?;
        let timing = if in_background {
            StepTiming::Background
        } else {
            let captures = match step.get("capture") {
                Some(capture) => read_captures(capture, &format!("{pointer}/capture"))?,
                None => Vec::new(),
            };

            StepTiming::InOrder { captures }
        };
        let expect = StepExpectation::read(step.get("expect"), &format!("{pointer}/expect"))?;

        Ok(Self {
            title,
            wait_for_hook_call,
            request,
            timing,
            expect,
        })
    }
}

impl ScriptStep {
    fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let step = object_at(Some(value), pointer, Some(&SCRIPT_STEP_MEMBERS))?;
        let title = read_title(step.get("title"), pointer)?;
        let script = SampleAppScript::read(step.get("script"), &format!("{pointer}/script"))?;

        Ok(Self { title, script })
    }
}

fn read_title(value: Option<&JsonValue>, pointer: &str) -> Result<Option<String>, JsonReadError> {
    value
        .map(|title| string_at(Some(title), &format!("{pointer}/title")).map(str::to_owned))
        .transpose()
}
