//! The routes a sample app serves beside the contract: a script load, the hook calls it recorded
//! and the lines it logged, under the same paths and JSON bodies in every language.

use seampact_json::{JsonValue, stringify_json};

use crate::http_target::{HttpTarget, OutgoingRequest};
use crate::received_response::ReceivedResponse;
use crate::recorded_hook_call::RecordedHookCall;
use crate::sample_app_script::SampleAppScript;
use crate::step_error::StepError;

const SCRIPT_ROUTE: &str = "/__seampact/script";
const HOOK_CALLS_ROUTE: &str = "/__seampact/hook-calls";
const LOG_LINES_ROUTE: &str = "/__seampact/log-lines";
const NO_CONTENT: u16 = 204;
const OK: u16 = 200;

impl HttpTarget {
    /// Loads the doubles' script, which empties the recorded calls and log lines.
    pub(crate) fn load_script(&self, script: &SampleAppScript) -> Result<(), StepError> {
        let response = self.send(&OutgoingRequest {
            method: "PUT".to_owned(),
            path: SCRIPT_ROUTE.to_owned(),
            target: SCRIPT_ROUTE.to_owned(),
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: Some(stringify_json(&script.to_json()).into_bytes()),
        })?;

        if response.status != NO_CONTENT {
            return Err(StepError::ControlRoute(format!(
                "PUT {SCRIPT_ROUTE} answered {}, expected {NO_CONTENT}: the sample app serves no \
                 script control route",
                response.status
            )));
        }

        Ok(())
    }

    /// The hook calls recorded since the last script load, in call order.
    pub(crate) fn hook_calls(&self) -> Result<Vec<RecordedHookCall>, StepError> {
        let malformed = || {
            StepError::ControlRoute(format!(
                "GET {HOOK_CALLS_ROUTE} answered no '{{ \"calls\": [{{ \"hook\", \"operation\" }}] \
                 }}'"
            ))
        };
        let body = self.read_control_route(HOOK_CALLS_ROUTE)?;
        let calls = match body.json {
            Some(JsonValue::Object(mut answer)) => match answer.remove("calls") {
                Some(JsonValue::Array(calls)) => calls,
                _ => return Err(malformed()),
            },
            _ => return Err(malformed()),
        };

        calls
            .iter()
            .enumerate()
            .map(|(index, call)| {
                RecordedHookCall::read(call, &format!("/calls/{index}")).map_err(|fault| {
                    StepError::ControlRoute(format!(
                        "GET {HOOK_CALLS_ROUTE} answered a call that is not one at '{}': {}",
                        fault.pointer, fault.reason
                    ))
                })
            })
            .collect()
    }

    /// The lines the app logged since the last script load.
    pub(crate) fn log_lines(&self) -> Result<Vec<String>, StepError> {
        let malformed = || {
            StepError::ControlRoute(format!(
                "GET {LOG_LINES_ROUTE} answered no '{{ \"lines\": string[] }}'"
            ))
        };
        let body = self.read_control_route(LOG_LINES_ROUTE)?;
        let lines = match body.json {
            Some(JsonValue::Object(mut answer)) => match answer.remove("lines") {
                Some(JsonValue::Array(lines)) => lines,
                _ => return Err(malformed()),
            },
            _ => return Err(malformed()),
        };

        lines
            .into_iter()
            .map(|line| match line {
                JsonValue::String(line) => Ok(line),
                _ => Err(malformed()),
            })
            .collect()
    }

    fn read_control_route(&self, route: &str) -> Result<ReceivedResponse, StepError> {
        let response = self.send(&OutgoingRequest {
            method: "GET".to_owned(),
            path: route.to_owned(),
            target: route.to_owned(),
            headers: Vec::new(),
            body: None,
        })?;

        if response.status != OK {
            return Err(StepError::ControlRoute(format!(
                "GET {route} answered {}, expected {OK}",
                response.status
            )));
        }

        Ok(response)
    }
}
