use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::object_at;

use crate::client_call::ClientCall;
use crate::expected_outcome::{ExpectedOutcome, OutcomeKind};
use crate::expected_request::ExpectedRequest;
use crate::member_fault::member_fault;
use crate::scripted_response::ScriptedResponse;

const STEP_MEMBERS: [&str; 4] = ["call", "request", "response", "outcome"];

/// One call of the generated client and what must come of it.
#[derive(Debug, Clone)]
pub struct ClientStep {
    /// What the driver calls.
    pub call: ClientCall,
    /// What travels over the wire.
    pub exchange: Exchange,
    /// What the driver must report.
    pub outcome: ExpectedOutcome,
}

/// What a step sends and receives.
#[derive(Debug, Clone)]
pub enum Exchange {
    /// The client sends nothing: the call fails before it.
    NoRequest,
    /// The client sends one request, which the fake server checks and answers.
    Answered {
        /// What must arrive.
        request: Box<ExpectedRequest>,
        /// What the fake server answers.
        response: Box<ScriptedResponse>,
    },
}

impl ClientStep {
    pub(crate) fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let step = object_at(Some(value), pointer, Some(&STEP_MEMBERS))?;
        let call = ClientCall::read(step.get("call"), &format!("{pointer}/call"))?;
        let exchange = Exchange::read(step.get("request"), step.get("response"), pointer)?;
        let outcome = ExpectedOutcome::read(step.get("outcome"), &format!("{pointer}/outcome"))?;

        if matches!(exchange, Exchange::NoRequest) && outcome.kind != OutcomeKind::Failed {
            return Err(member_fault(
                &format!("{pointer}/outcome/kind"),
                "a call that sends no request can only report `failed`",
            ));
        }

        Ok(Self {
            call,
            exchange,
            outcome,
        })
    }
}

impl Exchange {
    fn read(
        request: Option<&JsonValue>,
        response: Option<&JsonValue>,
        step_pointer: &str,
    ) -> Result<Self, JsonReadError> {
        let request_pointer = format!("{step_pointer}/request");
        let response_pointer = format!("{step_pointer}/response");

        match request {
            None => Err(member_fault(
                &request_pointer,
                "a step says what must arrive, or `null` when nothing may arrive",
            )),
            Some(JsonValue::Null) if response.is_some() => Err(member_fault(
                &response_pointer,
                "leave the response out when nothing may arrive",
            )),
            Some(JsonValue::Null) => Ok(Self::NoRequest),
            Some(request) => Ok(Self::Answered {
                request: Box::new(ExpectedRequest::read(request, &request_pointer)?),
                response: Box::new(ScriptedResponse::read(response, &response_pointer)?),
            }),
        }
    }
}
