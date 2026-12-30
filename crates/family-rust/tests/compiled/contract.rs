// Reads whole requests and answers refusals with the tables of the reference contract. The statuses, headers and
// members of the refusals are those of the contract's `bare` format, whose template is the Node servers' too.

use std::error::Error;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use ::seampact_runtime::{
    BoxError, ClaimId, DecodedRequest, Failure, Headers, IdempotencyBegin, IdempotencyClaim,
    IdempotencyStore, Reply, RequestContract, StoredReply, TaskSpawner,
};
use serde_json::{Value, json};

use super::contract::{
    API, PAYMENTS_IDENTITY, PAYMENTS_REQUEST, UPDATE_TASK_IDEMPOTENCY, UPDATE_TASK_IDENTITY,
    UPDATE_TASK_OPERATION, UPDATE_TASK_REQUEST,
};
use super::validate;

const CHANNEL: &str = "0190b2a4-7c1e-7000-8000-000000000001";
const JSON: (&str, &str) = ("content-type", "application/json");
const SESSION: (&str, &str) = ("cookie", "__Host-session=s");

type TestResult = Result<(), Box<dyn Error>>;

fn task_path(task_id: &str) -> String {
    format!("/tasks-service/v1/channels/{CHANNEL}/tasks/{task_id}")
}

fn headers(fields: &[(&str, &str)]) -> Headers {
    fields.iter().copied().collect()
}

fn decoded(
    contract: &RequestContract,
    path: &str,
    fields: &[(&str, &str)],
    body: &str,
) -> Result<DecodedRequest, Failure> {
    let head = contract.open(path, "", &headers(fields))?;

    Ok(head.decode_body(body.as_bytes())?)
}

/// The status and the body `updateTask` answers `outcome` with.
fn answer<Success>(outcome: Result<Success, Failure>) -> Result<(u16, Value), Box<dyn Error>> {
    let failure = outcome.err().ok_or("nothing was refused")?;
    let failed = UPDATE_TASK_OPERATION.failure_reply(failure);

    if let Some(cause) = failed.unexpected {
        return Err(cause);
    }

    written(&failed.reply)
}

fn written(reply: &Reply) -> Result<(u16, Value), Box<dyn Error>> {
    let media: Vec<(&str, &[u8])> = reply.headers().iter().collect();

    assert_eq!(media, [("content-type", &b"application/problem+json"[..])]);

    Ok((reply.status(), serde_json::from_slice(reply.body())?))
}

/// The body of a refusal without parameters.
fn problem(code: &str, status: u16) -> (u16, Value) {
    let body = json!({ "type": code, "status": status, "code": code, "nature": "refused" });

    (status, body)
}

/// The body of a refusal with the member `name` beside those of every problem.
fn problem_with(code: &str, status: u16, name: &str, value: Value) -> (u16, Value) {
    let (status, mut body) = problem(code, status);

    body[name] = value;

    (status, body)
}

#[test]
fn a_good_request_is_read_up_to_the_handler_s_input() -> TestResult {
    let body = r#"{"title":"New","expectedVersion":3}"#;
    let fields = [
        JSON,
        ("Idempotency-Key", "k"),
        ("authorization", "Bearer t"),
    ];
    let request = decoded(&UPDATE_TASK_REQUEST, &task_path(CHANNEL), &fields, body)?;

    assert_eq!(request.path()["taskId"], CHANNEL);
    assert_eq!(request.headers()["idempotency-key"], "k");

    let input = validate::update_task(&request).map_err(|issues| format!("{issues:?}"))?;

    assert_eq!(input.body.expected_version, 3);

    let credentials = UPDATE_TASK_IDENTITY.required_credentials(&headers(&fields))?;

    assert_eq!(credentials.get("bearer"), Some("t"));

    Ok(())
}

#[test]
fn a_signed_body_keeps_its_bytes_and_asks_no_credential() -> TestResult {
    let path = "/tasks-service/v1/hooks/payments";
    let body = r#"{ "id" : 1 }"#;
    let request = decoded(&PAYMENTS_REQUEST, path, &[JSON], body)?;

    assert_eq!(request.raw_body(), Some(body.as_bytes()));
    assert!(PAYMENTS_IDENTITY.credentials(&Headers::new())?.is_none());

    Ok(())
}

#[test]
fn a_request_the_contract_does_not_read_is_refused_with_its_code() -> TestResult {
    let path = task_path(CHANNEL);
    let limit_bytes = 1024 * 1024;
    let too_large = "a".repeat(limit_bytes + 1);
    let refused = |fields: &[(&str, &str)], path: &str, body: &str| {
        answer(decoded(&UPDATE_TASK_REQUEST, path, fields, body))
    };

    assert_eq!(
        refused(&[("content-type", "text/plain")], &path, "text")?,
        problem("api.unsupported_media_type", 415)
    );
    assert_eq!(
        refused(&[JSON], &path, &too_large)?,
        problem_with(
            "api.payload_too_large",
            413,
            "limitBytes",
            json!(limit_bytes)
        )
    );

    let (status, body) = refused(&[JSON], &task_path("%FF"), "{}")?;

    assert_eq!(status, 400);
    assert_eq!(body["code"], "api.schema_invalid");
    assert_eq!(body["issues"][0]["pointer"], "/taskId");

    Ok(())
}

#[test]
fn a_path_value_of_another_form_is_an_issue_on_that_parameter() -> TestResult {
    let request = decoded(
        &UPDATE_TASK_REQUEST,
        &task_path("not-a-uuid"),
        &[JSON, ("idempotency-key", "k")],
        r#"{"expectedVersion":3}"#,
    )?;
    let refused = validate::update_task(&request).map_err(Failure::from);
    let issues = json!([{ "pointer": "/taskId", "rule": "format" }]);

    assert_eq!(
        answer(refused)?,
        problem_with("api.schema_invalid", 400, "issues", issues)
    );

    Ok(())
}

#[test]
fn a_path_no_operation_serves_has_the_api_s_404() -> TestResult {
    let expected = problem("api.not_found", 404);
    let under_base_path = API
        .not_served("/tasks-service/v1/nothing")
        .ok_or("no reply")?;

    assert_eq!(written(&under_base_path)?, expected);
    assert_eq!(
        written(&UPDATE_TASK_OPERATION.method_not_served())?,
        expected
    );
    assert!(API.not_served("/elsewhere").is_none());

    Ok(())
}

#[test]
fn a_caller_without_credentials_or_csrf_value_is_refused() -> TestResult {
    let refused = |fields: &[(&str, &str)]| {
        answer(UPDATE_TASK_IDENTITY.required_credentials(&headers(fields)))
    };

    assert_eq!(refused(&[])?, problem("api.unauthenticated", 401));
    assert_eq!(refused(&[SESSION])?, problem("api.csrf_invalid", 403));

    let with_csrf = headers(&[SESSION, ("x-csrf-token", "c")]);
    let credentials = UPDATE_TASK_IDENTITY.required_credentials(&with_csrf)?;

    assert_eq!(credentials.get("sessionCookie"), Some("s"));
    assert_eq!(credentials.csrf_token(), Some("c"));

    Ok(())
}

/// Answers every claim the same.
struct FixedStore(IdempotencyBegin);

impl IdempotencyStore for FixedStore {
    async fn begin(&self, _: &IdempotencyClaim) -> Result<IdempotencyBegin, BoxError> {
        Ok(self.0.clone())
    }

    async fn complete(&self, _: &ClaimId, _: StoredReply) -> Result<(), BoxError> {
        Ok(())
    }

    async fn abandon(&self, _: &ClaimId) -> Result<(), BoxError> {
        Ok(())
    }
}

/// What `updateTask` answers when its key is claimed in a store that says `begin`.
fn claimed(begin: IdempotencyBegin) -> Result<(u16, Value), Box<dyn Error>> {
    let fields = [JSON, ("idempotency-key", "k")];
    let request = decoded(&UPDATE_TASK_REQUEST, &task_path(CHANNEL), &fields, "{}")?;
    // No store here waits: one poll ends the task.
    let spawner = TaskSpawner::new(|mut task| {
        let _ = task.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    });
    let claim = UPDATE_TASK_IDEMPOTENCY.claim(&request, None, Arc::new(FixedStore(begin)), spawner);

    match pin!(claim).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(outcome) => answer(outcome),
        Poll::Pending => Err("the claim waits".into()),
    }
}

#[test]
fn a_key_in_use_is_refused_with_its_code() -> TestResult {
    assert_eq!(
        claimed(IdempotencyBegin::Running)?,
        problem_with(
            "api.idempotency_in_progress",
            409,
            "nature",
            json!("unavailable")
        )
    );
    assert_eq!(
        claimed(IdempotencyBegin::Mismatch)?,
        problem("api.idempotency_key_reused", 422)
    );

    Ok(())
}

#[test]
fn a_refused_member_of_the_body_is_named_in_the_403() -> TestResult {
    let denial = Failure::declared(&super::operations::API_FORBIDDEN);
    let refused = UPDATE_TASK_OPERATION
        .check_restricted_field("/effort", ::seampact_runtime::Decision::Deny(denial));

    assert_eq!(
        answer(refused)?,
        problem_with("api.forbidden", 403, "pointer", json!("/effort"))
    );

    Ok(())
}
