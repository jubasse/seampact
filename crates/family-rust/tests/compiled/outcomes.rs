// Runs what the handlers answer through the generated conversions. A test module of `operations` holds this file, since
// the conversions are not public. The replies are those `handlerReply` and `renderContractReply` of the Node servers
// gave for the same answers of the same contract, but where a test names a difference (ADR 0033).

use std::collections::BTreeMap;
use std::error::Error;

use ::seampact_runtime::{
    AbsentMember, ApiContract, ErrorFormat, FailureReply, MemberName, ObjectTemplate,
    OperationContract, SlotPath, Template, TemplateMember,
};

use super::*;

const PATH: &str = "/v1/tasks";
const JSON: (&str, &str) = ("content-type", "application/json");
const PROBLEM: (&str, &str) = ("content-type", "application/problem+json");

const fn member(name: &'static str, slot: &'static str) -> TemplateMember {
    TemplateMember::new(
        MemberName::Fixed(name),
        Template::Slot(SlotPath::new(slot, &[])),
    )
}

const FORMAT: ErrorFormat = ErrorFormat::new(
    "application/problem+json",
    Template::Object(
        ObjectTemplate::new(&[
            member("type", "code"),
            member("title", "title"),
            member("status", "status"),
            member("code", "code"),
            member("nature", "nature"),
        ])
        .merging("params"),
    ),
    AbsentMember::Omitted,
);
const API: ApiContract = ApiContract::new("tasks", &["/v1"], &FORMAT, &API_INTERNAL);
const OPERATION: OperationContract = OperationContract::new(&API, "anyTask", &FORMAT, &[]);

type TestResult = Result<(), Box<dyn Error>>;

/// The body of `reply`, once its status and its headers are those expected.
fn body_of(reply: Reply, status: u16, headers: &[(&str, &str)]) -> Result<String, Box<dyn Error>> {
    let (sent_status, sent_headers, sent_body) = reply.into_parts();
    let headers: Headers = headers.iter().copied().collect();

    assert_eq!(sent_status, status);
    assert!(sent_headers.iter().eq(headers.iter()), "{sent_headers:?}");

    Ok(String::from_utf8(sent_body)?)
}

fn assert_reply(reply: Reply, status: u16, headers: &[(&str, &str)], body: &str) -> TestResult {
    assert_eq!(body_of(reply, status, headers)?, body);

    Ok(())
}

/// Compares the members alone: the runtime writes them in alphabetical order, Node in the order of the format.
fn assert_problem(reply: Reply, status: u16, headers: &[(&str, &str)], body: &str) -> TestResult {
    let sent: serde_json::Value = serde_json::from_str(&body_of(reply, status, headers)?)?;
    let expected: serde_json::Value = serde_json::from_str(body)?;

    assert_eq!(sent, expected);

    Ok(())
}

fn task(number: i64) -> schemas::Task {
    schemas::Task {
        task_id: format!("0190b2a4-7c1e-7000-8000-00000000000{number}"),
        title: "a".to_owned(),
        state: schemas::TaskState::Open,
        effort: None,
        version: number,
        created_at: "2026-01-01T00:00:00Z".to_owned(),
    }
}

fn task_json(number: i64) -> String {
    format!(
        "{{\"taskId\":\"0190b2a4-7c1e-7000-8000-00000000000{number}\",\"title\":\"a\",\"state\":\"open\",\
         \"version\":{number},\"createdAt\":\"2026-01-01T00:00:00Z\"}}"
    )
}

/// The members of `task_json` in the order of their names, as a reply with a restricted member writes them.
fn sorted_task_json(number: i64) -> String {
    format!(
        "{{\"createdAt\":\"2026-01-01T00:00:00Z\",\"state\":\"open\",\
         \"taskId\":\"0190b2a4-7c1e-7000-8000-00000000000{number}\",\"title\":\"a\",\"version\":{number}}}"
    )
}

/// The reply of an operation with a restricted member, all of whose members the caller may see.
macro_rules! whole_reply {
    ($result:expr) => {{
        let result = $result;
        let body = result.restricted_body()?;

        result.into_reply(PATH, &body)
    }};
}

fn created_at(location: &str) -> CreateTaskResult {
    CreateTaskResult::Status201(CreateTaskResponse201 {
        body: task(1),
        location: location.to_owned(),
        x_rank: Some(-3),
        x_first: None,
    })
}

/// Node refuses a contract whose handler answers a header; the body and the status are its own.
#[test]
fn a_success_carries_its_body_and_the_headers_its_handler_gives() -> TestResult {
    let reply = whole_reply!(created_at("/v1/tasks/1"))?;
    let headers = [JSON, ("location", "/v1/tasks/1"), ("x-rank", "-3")];

    assert_reply(reply, 201, &headers, &sorted_task_json(1))
}

#[test]
fn a_success_without_a_body_has_no_content_type() -> TestResult {
    let result = PurgeTaskResult::Status204(PurgeTaskResponse204 {});

    assert_reply(result.into_reply(PATH)?, 204, &[], "")
}

#[test]
fn a_lone_body_becomes_its_result() -> TestResult {
    let listed = whole_reply!(ListTasksResult::from(vec![task(2), task(1)]))?;
    let updated = whole_reply!(UpdateTaskResult::from(task(1)))?;
    let list = format!("[{},{}]", sorted_task_json(2), sorted_task_json(1));

    assert_reply(listed, 200, &[JSON], &list)?;
    assert_reply(updated, 200, &[JSON], &sorted_task_json(1))
}

/// Node keeps the order of the handler: `b`, then `a`.
#[test]
fn a_table_is_written_in_the_order_of_its_keys() -> TestResult {
    let table = BTreeMap::from([("b".to_owned(), task(2)), ("a".to_owned(), task(1))]);
    let reply = whole_reply!(GetTasksBatchResult::from(table))?;
    let body = format!(
        "{{\"a\":{},\"b\":{}}}",
        sorted_task_json(1),
        sorted_task_json(2)
    );

    assert_reply(reply, 200, &[JSON], &body)
}

#[test]
fn a_hidden_member_is_absent_from_the_reply_of_each_item_of_a_table() -> TestResult {
    let estimated = |number| schemas::Task {
        effort: Some(3),
        ..task(number)
    };
    let table = BTreeMap::from([("a".to_owned(), estimated(1)), ("b".to_owned(), task(2))]);
    let result = GetTasksBatchResult::from(table);
    let mut body = result.restricted_body()?;
    let holders = body.holders("Task", "/effort");

    assert_eq!(holders.len(), 1);

    for holder in &holders {
        body.hide(holder);
    }

    let expected = format!(
        "{{\"a\":{},\"b\":{}}}",
        sorted_task_json(1),
        sorted_task_json(2)
    );

    assert_reply(result.into_reply(PATH, &body)?, 200, &[JSON], &expected)
}

fn internal(reply: FailureReply) -> Result<String, Box<dyn Error>> {
    let cause = reply.unexpected.ok_or("the failure is not reported")?;
    let body = r#"{"type":"api.internal","status":500,"code":"api.internal","nature":"failed"}"#;

    assert_problem(reply.reply, 500, &[PROBLEM], body)?;

    Ok(cause.to_string())
}

/// Node finds the line break only when it writes the reply.
#[test]
fn a_header_with_a_line_break_is_the_api_s_500() -> TestResult {
    let Err(failure) = whole_reply!(created_at("/v1/tasks/1\r\nset-cookie: a=b")) else {
        return Err("the header is sent".into());
    };
    let cause = internal(OPERATION.failure_reply(failure))?;

    assert!(cause.contains("'location'"), "{cause}");

    Ok(())
}

#[test]
fn a_declared_error_has_its_status_and_its_parameters() -> TestResult {
    let forbidden = |pointer: Option<&str>| {
        UpdateTaskErrors::ApiForbidden(schemas::ApiForbiddenParams {
            pointer: pointer.map(str::to_owned),
        })
    };
    let limited = CreateTaskErrors::ApiRateLimited(schemas::ApiRateLimitedParams {
        retry_after_ms: 1500,
    });

    for (failure, status, headers, body) in [
        (
            UpdateTaskErrors::ApiNotFound.into_failure(),
            404,
            &[PROBLEM][..],
            r#"{"type":"api.not_found","status":404,"code":"api.not_found","nature":"refused"}"#,
        ),
        (
            forbidden(Some("/state")).into_failure(),
            403,
            &[PROBLEM],
            r#"{"type":"api.forbidden","status":403,"code":"api.forbidden","nature":"refused","pointer":"/state"}"#,
        ),
        (
            forbidden(None).into_failure(),
            403,
            &[PROBLEM],
            r#"{"type":"api.forbidden","status":403,"code":"api.forbidden","nature":"refused"}"#,
        ),
        (
            limited.into_failure(),
            429,
            &[PROBLEM, ("retry-after", "2")],
            r#"{"type":"api.rate_limited","status":429,"code":"api.rate_limited","nature":"unavailable","retryAfterMs":1500}"#,
        ),
    ] {
        let reply = OPERATION.failure_reply(failure);

        assert!(reply.unexpected.is_none());
        assert_problem(reply.reply, status, headers, body)?;
    }

    Ok(())
}

#[test]
fn a_titled_error_with_a_sensitive_parameter_is_not_stored() -> TestResult {
    let error = PurgeTaskErrors::QuotaReached(schemas::ApiRateLimitedParams {
        retry_after_ms: 1500,
    });
    let headers = [
        PROBLEM,
        ("retry-after", "1500"),
        ("cache-control", "no-store"),
    ];

    assert_problem(
        OPERATION.failure_reply(error.into_failure()).reply,
        429,
        &headers,
        r#"{"type":"quota.reached","title":"The quota is \"used\".","status":429,"code":"quota.reached","nature":"unavailable","retryAfterMs":1500}"#,
    )
}

#[test]
fn an_undeclared_error_is_the_api_s_500_with_its_cause() -> TestResult {
    let error = HealthErrors::Internal("the disk is full".into());

    assert_eq!(error.to_string(), "the operation failed");
    assert_eq!(
        error.source().map(ToString::to_string).as_deref(),
        Some("the disk is full")
    );
    assert_eq!(
        internal(OPERATION.failure_reply(error.into_failure()))?,
        "the disk is full"
    );

    Ok(())
}

#[test]
fn a_declared_error_shows_its_code_and_has_no_source() {
    let error = CreateTaskErrors::ApiRateLimited(schemas::ApiRateLimitedParams {
        retry_after_ms: 1500,
    });

    assert_eq!(error.to_string(), "api.rate_limited");
    assert!(error.source().is_none());
}

/// No handler can write it: a hook of the app could. Node answers the code without its parameter.
#[test]
fn an_error_without_a_required_parameter_is_the_api_s_500() -> TestResult {
    let cause = internal(OPERATION.failure_reply(Failure::declared(&API_RATE_LIMITED)))?;

    assert!(cause.contains("'retryAfterMs'"), "{cause}");

    Ok(())
}
