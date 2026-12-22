use camino::Utf8PathBuf;
use seampact_json::{JsonNumber, JsonObject, JsonValue, stringify_json};
use seampact_test_harness::{CaseHeader, CaseResult, Placeholders, SuiteProfile, SuiteReport};

use crate::client_call::ClientCall;
use crate::client_case::ClientCase;
use crate::client_step::{ClientStep, Exchange};
use crate::client_suite_error::ClientSuiteError;
use crate::expected_outcome::ExpectedOutcome;
use crate::expected_request::ExpectedRequest;
use crate::http_message::HttpRequest;
use crate::outcome_check::{OutcomeVerdict, judge_outcome};
use crate::reference_contract::ReferenceContract;
use crate::request_check::request_failures;
use crate::wire_response::WireResponse;

const PROTOCOL_PREFIX: &str = "/__seampact/";
const STEPS_PATH: &str = "/__seampact/client/steps";
const OUTCOME_PATH: &str = "/__seampact/client/outcome";
/// The credentials a case names as `{{userToken}}` and `{{serviceJwt}}`.
const CREDENTIALS: [(&str, &str); 2] = [
    ("userToken", "seampact-user-token"),
    ("serviceJwt", "seampact-service-jwt"),
];

/// What a run is asked to prove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOptions {
    /// The target the report names.
    pub target: String,
    /// The apis the run generated a client for.
    pub apis: Vec<String>,
}

/// One run: the cases to send, what the driver did so far and the judgement of each step.
#[derive(Debug)]
pub struct ClientSession {
    target: String,
    cases: Vec<PlannedCase>,
    /// The faults of a run that sends no step, which no case can hold.
    faults_without_a_step: Vec<String>,
}

#[derive(Debug)]
struct PlannedCase {
    header: CaseHeader,
    /// Why the run does not send the case; a refused case has no step.
    refusal: Option<String>,
    steps: Vec<PlannedStep>,
}

#[derive(Debug)]
struct PlannedStep {
    id: String,
    call: ClientCall,
    exchange: PlannedExchange,
    outcome: ExpectedOutcome,
    requests_received: usize,
    posted: Option<JsonValue>,
    failures: Vec<String>,
}

#[derive(Debug)]
enum PlannedExchange {
    NoRequest,
    Answered {
        request: Box<ExpectedRequest>,
        response: WireResponse,
    },
}

impl ClientSession {
    /// Plans the cases of `case_values` that run in the `default` profile: fills their
    /// placeholders and writes their responses in `contract`.
    ///
    /// # Errors
    ///
    /// A case does not follow the format, or calls what `contract` cannot answer.
    pub fn plan(
        contract: &ReferenceContract,
        case_values: &[(Utf8PathBuf, JsonValue)],
        options: RunOptions,
    ) -> Result<Self, ClientSuiteError> {
        let mut cases = Vec::with_capacity(case_values.len());

        for (path, value) in case_values {
            let credentials =
                CREDENTIALS.map(|(name, token)| (name.to_owned(), JsonValue::text(token)));
            let filled = Placeholders::new(credentials).fill(value)?;
            let case = ClientCase::read(&filled, path.as_str())?;

            if case.header.runs_in_profile(&SuiteProfile::Default) {
                cases.push(planned_case(contract, case, &options)?);
            }
        }

        Ok(Self {
            target: options.target,
            cases,
            faults_without_a_step: Vec::new(),
        })
    }

    /// What went wrong in a run that sends no step; a run with one of these has not passed.
    #[must_use]
    pub fn faults_without_a_step(&self) -> &[String] {
        &self.faults_without_a_step
    }

    /// The report of the run: a step without an outcome fails its case.
    #[must_use]
    pub fn into_report(self) -> SuiteReport {
        let cases = self
            .cases
            .into_iter()
            .map(|case| case.into_result(&self.target))
            .collect();

        SuiteReport::new(self.target, SuiteProfile::Default, cases)
    }

    /// The answer to one request of the driver, a protocol call or a step's request.
    pub(crate) fn answer(&mut self, request: &HttpRequest) -> WireResponse {
        match (request.method.as_str(), request.target.as_str()) {
            ("GET", STEPS_PATH) => json_response(&self.served_steps()),
            ("POST", OUTCOME_PATH) => self.record_outcome(&request.body),
            (_, target) if target.starts_with(PROTOCOL_PREFIX) => {
                let fault = format!("the driver protocol has no {} {target}", request.method);

                self.refuse(404, fault)
            }
            _ => self.answer_step(request),
        }
    }

    /// Fails the running step for `fault`, and says it to the client with `status`.
    pub(crate) fn refuse(&mut self, status: u16, fault: String) -> WireResponse {
        let response = WireResponse {
            status,
            headers: vec![("content-type".to_owned(), "text/plain".to_owned())],
            body: fault.clone().into_bytes(),
        };

        self.fail_running_step(fault);

        response
    }

    // A fault after the last outcome belongs to the last step.
    fn fail_running_step(&mut self, fault: String) {
        let mut steps = self.cases.iter_mut().flat_map(|case| &mut case.steps);
        let mut last = None;

        for step in &mut steps {
            if step.posted.is_none() {
                step.failures.push(fault);

                return;
            }

            last = Some(step);
        }

        match last {
            Some(step) => step
                .failures
                .push(format!("after the last outcome, {fault}")),
            None => self.faults_without_a_step.push(fault),
        }
    }

    fn running_step(&mut self) -> Option<&mut PlannedStep> {
        self.cases
            .iter_mut()
            .flat_map(|case| &mut case.steps)
            .find(|step| step.posted.is_none())
    }

    fn served_steps(&self) -> JsonValue {
        let steps = self
            .cases
            .iter()
            .flat_map(|case| &case.steps)
            .map(PlannedStep::served)
            .collect();

        JsonValue::Object(JsonObject::from_iter([(
            "steps".to_owned(),
            JsonValue::Array(steps),
        )]))
    }

    fn record_outcome(&mut self, body: &[u8]) -> WireResponse {
        let posted: Option<JsonValue> = serde_json::from_slice(body).ok();
        let members = posted.as_ref().and_then(JsonValue::as_object);
        let step_id = members
            .and_then(|members| members.get("step"))
            .and_then(JsonValue::as_text);
        let outcome = members.and_then(|members| members.get("outcome"));

        let (Some(step_id), Some(outcome)) = (step_id, outcome) else {
            let fault = format!(
                "the driver posted '{}', not a step and its outcome",
                String::from_utf8_lossy(body)
            );

            return self.refuse(400, fault);
        };

        match self.running_step() {
            Some(step) if step.id == step_id => {
                step.posted = Some(outcome.clone());

                WireResponse {
                    status: 204,
                    headers: Vec::new(),
                    body: Vec::new(),
                }
            }
            _ => self.refuse(
                400,
                format!("the driver posted an outcome for '{step_id}' out of turn"),
            ),
        }
    }

    fn answer_step(&mut self, request: &HttpRequest) -> WireResponse {
        let sent = format!("{} {}", request.method, request.target);
        let Some(step) = self.running_step() else {
            return self.refuse(500, format!("the client sent {sent}"));
        };

        step.requests_received += 1;

        let PlannedExchange::Answered {
            request: expected,
            response,
        } = &step.exchange
        else {
            return self.refuse(500, format!("the client sent {sent}, nothing may arrive"));
        };

        if step.requests_received > 1 {
            step.failures.push(format!("a second request: {sent}"));
        } else {
            step.failures.extend(request_failures(expected, request));
        }

        response.clone()
    }
}

fn planned_case(
    contract: &ReferenceContract,
    case: ClientCase,
    options: &RunOptions,
) -> Result<PlannedCase, ClientSuiteError> {
    let refusal = refusal_of(&case, options);
    let steps = if refusal.is_some() {
        Vec::new()
    } else {
        case.steps
            .into_iter()
            .enumerate()
            .map(|(index, step)| planned_step(contract, &case.header.id, index, step))
            .collect::<Result<_, _>>()?
    };

    Ok(PlannedCase {
        header: case.header,
        refusal,
        steps,
    })
}

fn refusal_of(case: &ClientCase, options: &RunOptions) -> Option<String> {
    if !case.needs.is_empty() {
        let needs: Vec<&str> = case.needs.iter().map(|need| need.as_str()).collect();

        return Some(format!("the case needs {}", needs.join(", ")));
    }

    let missing_api = case
        .header
        .apis
        .iter()
        .chain(case.steps.iter().map(|step| &step.call.api))
        .find(|api| !options.apis.contains(api));

    if let Some(api) = missing_api {
        return Some(format!("the run does not generate the api {api}"));
    }

    case.header.outside_targets_reason(&options.target)
}

fn planned_step(
    contract: &ReferenceContract,
    case_id: &str,
    index: usize,
    step: ClientStep,
) -> Result<PlannedStep, ClientSuiteError> {
    let (api_contract, operation) = contract.operation(&step.call.api, &step.call.operation)?;
    let exchange = match step.exchange {
        Exchange::NoRequest => PlannedExchange::NoRequest,
        Exchange::Answered { request, response } => PlannedExchange::Answered {
            request,
            response: WireResponse::of(&response, api_contract, operation)?,
        },
    };

    Ok(PlannedStep {
        id: format!("{case_id}/{index}"),
        call: step.call,
        exchange,
        outcome: step.outcome,
        requests_received: 0,
        posted: None,
        failures: Vec::new(),
    })
}

impl PlannedStep {
    /// The step as the driver reads it: what to call, never what to expect.
    fn served(&self) -> JsonValue {
        let call = &self.call;
        let mut members = JsonObject::from_iter([
            ("id".to_owned(), JsonValue::text(&self.id)),
            ("api".to_owned(), JsonValue::text(&call.api)),
            ("operation".to_owned(), JsonValue::text(&call.operation)),
        ]);

        if let Some(input) = &call.input {
            members.insert("input".to_owned(), input.clone());
        }

        if !call.client_headers.is_empty() {
            let headers = call
                .client_headers
                .iter()
                .map(|(name, value)| (name.clone(), JsonValue::text(value)))
                .collect();

            members.insert("clientHeaders".to_owned(), JsonValue::Object(headers));
        }

        if let Some(timeout) = call.timeout_ms {
            let timeout = i64::try_from(timeout).unwrap_or(i64::MAX);

            members.insert(
                "timeoutMs".to_owned(),
                JsonValue::Number(JsonNumber::from_i64(timeout)),
            );
        }

        JsonValue::Object(members)
    }
}

impl PlannedCase {
    fn into_result(self, target: &str) -> CaseResult {
        if let Some(reason) = self.refusal {
            return CaseResult::refused(&self.header, target, reason);
        }

        let mut failures = Vec::new();
        let mut unsupported = None;

        for (index, mut step) in self.steps.into_iter().enumerate() {
            match step
                .posted
                .as_ref()
                .map(|posted| judge_outcome(&step.outcome, posted))
            {
                None => step.failures.push("no outcome was posted".to_owned()),
                Some(OutcomeVerdict::Mismatch(mismatch)) => step.failures.push(mismatch),
                Some(OutcomeVerdict::Unsupported(outcome)) => {
                    unsupported = Some(format!(
                        "the client cannot call {}.{}: {outcome}",
                        step.call.api, step.call.operation
                    ));
                }
                Some(OutcomeVerdict::Expected) => {
                    let is_unsent = step.requests_received == 0
                        && matches!(step.exchange, PlannedExchange::Answered { .. });

                    if is_unsent {
                        step.failures.push("no request arrived".to_owned());
                    }
                }
            }

            failures.extend(
                step.failures
                    .into_iter()
                    .map(|failure| format!("step {index}: {failure}")),
            );
        }

        // A case with a failure stays failed, whatever else the client cannot call.
        match unsupported {
            Some(reason) if failures.is_empty() => {
                CaseResult::refused(&self.header, target, reason)
            }
            _ => CaseResult::ran(&self.header, target, failures),
        }
    }
}

fn json_response(value: &JsonValue) -> WireResponse {
    WireResponse {
        status: 200,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: stringify_json(value).into_bytes(),
    }
}
