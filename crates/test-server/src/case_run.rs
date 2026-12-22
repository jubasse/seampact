//! Runs the steps of one case, one after another, and answers each mismatch.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::{self, Scope, ScopedJoinHandle};
use std::time::{Duration, Instant};

use seampact_json::{JsonValue, stringify_json};
use seampact_test_harness::{HeaderCheck, Placeholders, SentRequest};

use crate::capture::Capture;
use crate::case_step::{CaseStep, RequestStep, StepTiming};
use crate::contract_path_reader::ContractPathReader;
use crate::http_target::HttpTarget;
use crate::log_lines_check::check_log_lines;
use crate::outgoing_request::outgoing_request;
use crate::received_response::ReceivedResponse;
use crate::recorded_hook_call::RecordedHookCall;
use crate::response_check::check_response;
use crate::sample_app_script::SampleAppScript;
use crate::server_case::HttpCase;
use crate::step_error::StepError;
use crate::step_expectation::{BodyExpectation, LogLinesExpectation, StepExpectation};

const HOOK_CALL_POLL: Duration = Duration::from_millis(25);

/// The state of the case being run.
pub(crate) struct CaseRun<'run> {
    pub(crate) target: &'run HttpTarget,
    pub(crate) request_timeout: Duration,
    /// Shared with the background steps, so a `{{uuid:...}}` is one value in the whole case.
    pub(crate) scope: Mutex<Placeholders>,
    pub(crate) reader: Option<&'run ContractPathReader<'run>>,
}

type BackgroundRun<'scope> = (String, ScopedJoinHandle<'scope, Vec<String>>);

impl CaseRun<'_> {
    /// Each mismatch of the case, none when it passes.
    pub(crate) fn run(&self, case: &HttpCase) -> Vec<String> {
        thread::scope(|threads| {
            let mut failures = Vec::new();
            // A background request runs beside the later steps; its failures are reported once
            // every step has run.
            let mut background = Vec::new();

            match self.run_steps(threads, case, &mut background, &mut failures) {
                Ok(()) => {
                    join_background(background, &mut failures);
                    self.check_hook_calls(case.hook_calls.as_deref(), &mut failures);
                }
                Err(error) => {
                    failures.push(error.to_string());
                    self.release_background(background, &mut failures);
                }
            }

            failures
        })
    }

    fn run_steps<'scope, 'env>(
        &'env self,
        threads: &'scope Scope<'scope, 'env>,
        case: &'env HttpCase,
        background: &mut Vec<BackgroundRun<'scope>>,
        failures: &mut Vec<String>,
    ) -> Result<(), StepError> {
        self.target.load_script(&case.script)?;

        let mut capture_targets = BTreeMap::new();

        for (index, step) in case.steps.iter().enumerate() {
            let step = match step {
                CaseStep::Script(load) => {
                    self.target.load_script(&load.script)?;
                    continue;
                }
                CaseStep::Request(step) => step,
            };
            let title = step
                .title
                .clone()
                .unwrap_or_else(|| format!("{} {}", step.request.method, step.request.path));
            let label = format!("step {index} ({title})");

            if matches!(step.timing, StepTiming::Background) {
                let mut targets = capture_targets.clone();
                let handle = threads.spawn(move || match self.run_step(step, &mut targets) {
                    Ok(found) => found,
                    Err(error) => vec![error.to_string()],
                });

                background.push((label, handle));
                continue;
            }

            let found = self.run_step(step, &mut capture_targets)?;

            failures.extend(
                found
                    .into_iter()
                    .map(|failure| format!("{label}: {failure}")),
            );
        }

        Ok(())
    }

    // A step failed before the case released what it holds: an empty script releases a held
    // request, so none outlives its case and answers from the next case's script.
    fn release_background(&self, background: Vec<BackgroundRun<'_>>, failures: &mut Vec<String>) {
        if background.is_empty() {
            return;
        }

        if let Err(error) = self.target.load_script(&SampleAppScript::default()) {
            failures.push(format!("releasing the background requests: {error}"));
        }

        join_background(background, failures);
    }

    fn check_hook_calls(&self, expected: Option<&[RecordedHookCall]>, failures: &mut Vec<String>) {
        let Some(expected) = expected else {
            return;
        };

        match self.target.hook_calls() {
            Ok(recorded) => {
                let listed = |calls: &[RecordedHookCall]| {
                    let calls = calls.iter().map(RecordedHookCall::to_json).collect();

                    stringify_json(&JsonValue::Array(calls))
                };
                let (expected, recorded) = (listed(expected), listed(&recorded));

                if expected != recorded {
                    failures.push(format!("hook calls {recorded}, expected {expected}"));
                }
            }
            Err(error) => failures.push(error.to_string()),
        }
    }

    fn scope(&self) -> MutexGuard<'_, Placeholders> {
        self.scope.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn run_step(
        &self,
        step: &RequestStep,
        capture_targets: &mut BTreeMap<String, String>,
    ) -> Result<Vec<String>, StepError> {
        if let Some(awaited) = &step.wait_for_hook_call
            && !self.hook_call_recorded(awaited)?
        {
            return Ok(vec![format!(
                "the sample app recorded no hook call {} within {} ms, so the request was not sent",
                stringify_json(&awaited.to_json()),
                self.request_timeout.as_millis()
            )]);
        }

        let outgoing = outgoing_request(&step.request, &mut self.scope(), capture_targets)?;
        let lines_before = match step.expect.log_lines {
            Some(_) => self.target.log_lines()?.len(),
            None => 0,
        };
        let mut response = self.target.send(&outgoing)?;
        let sent = SentRequest {
            method: &step.request.method,
            path: &outgoing.path,
        };
        let mut failures = self.read_through_format(&mut response, sent);

        if let Some(lines) = &step.expect.log_lines {
            failures.extend(self.log_lines_failures(lines, lines_before)?);
        }

        if let StepTiming::InOrder { captures } = &step.timing {
            for capture in captures {
                failures.extend(self.take_capture(capture, &response));
                capture_targets.insert(capture.name.clone(), outgoing.target.clone());
            }
        }

        // The status often explains a failed capture, so the expectation is checked and
        // reported too.
        match self.filled_expectation(&step.expect) {
            Ok(expectation) => failures.extend(check_response(&expectation, &response)),
            Err(error) if !failures.is_empty() => failures.push(error.to_string()),
            Err(error) => return Err(error),
        }

        Ok(failures)
    }

    fn hook_call_recorded(&self, awaited: &RecordedHookCall) -> Result<bool, StepError> {
        let deadline = Instant::now() + self.request_timeout;

        while Instant::now() < deadline {
            let recorded = self.target.hook_calls()?;

            if recorded
                .iter()
                .any(|call| call.hook == awaited.hook && call.operation == awaited.operation)
            {
                return Ok(true);
            }

            thread::sleep(HOOK_CALL_POLL);
        }

        Ok(false)
    }

    // A case written in bare terms sees a pack's response as the bare format would have written it.
    fn read_through_format(
        &self,
        response: &mut ReceivedResponse,
        request: SentRequest<'_>,
    ) -> Vec<String> {
        let (Some(reader), Some(json)) = (self.reader, &response.json) else {
            return Vec::new();
        };
        let read = reader.read(response.status, json, request);
        response.json = Some(read.json);

        read.failures
    }

    fn log_lines_failures(
        &self,
        expectation: &LogLinesExpectation,
        lines_before: usize,
    ) -> Result<Vec<String>, StepError> {
        let lines = self.target.log_lines()?;
        let step_lines = lines.get(lines_before..).unwrap_or_default();
        let mut scope = self.scope();
        let mut fill_all = |texts: &[String]| {
            texts
                .iter()
                .map(|text| scope.fill_text(text))
                .collect::<Result<Vec<_>, _>>()
        };
        let filled = LogLinesExpectation {
            contains: fill_all(&expectation.contains)?,
            excludes: fill_all(&expectation.excludes)?,
        };

        Ok(check_log_lines(&filled, step_lines))
    }

    // The failure of a capture the response does not hold.
    fn take_capture(&self, capture: &Capture, response: &ReceivedResponse) -> Option<String> {
        match capture.source.value_in(response) {
            Some(value) => {
                self.scope().capture(capture.name.clone(), value);

                None
            }
            None => Some(format!(
                "capture '{}': the response holds no {}",
                capture.name,
                stringify_json(&capture.source.written())
            )),
        }
    }

    fn filled_expectation(
        &self,
        expectation: &StepExpectation,
    ) -> Result<StepExpectation, StepError> {
        let mut scope = self.scope();
        let mut filled = expectation.clone();

        for (_, check) in &mut filled.headers {
            match check {
                HeaderCheck::Equals(text) | HeaderCheck::Excludes(text) => {
                    *text = scope.fill_text(text)?;
                }
                HeaderCheck::Contains(parts) => {
                    for part in parts {
                        *part = scope.fill_text(part)?;
                    }
                }
                HeaderCheck::Absent | HeaderCheck::Pattern(_) => {}
            }
        }

        match &mut filled.body {
            Some(BodyExpectation::Subset(body)) => *body = scope.fill(body)?,
            Some(BodyExpectation::Text(text)) => *text = scope.fill_text(text)?,
            None => {}
        }

        Ok(filled)
    }
}

fn join_background(background: Vec<BackgroundRun<'_>>, failures: &mut Vec<String>) {
    for (label, handle) in background {
        match handle.join() {
            Ok(found) => {
                failures.extend(
                    found
                        .into_iter()
                        .map(|failure| format!("{label}: {failure}")),
                );
            }
            Err(_) => failures.push(format!("{label}: the request's thread stopped on a bug")),
        }
    }
}
