//! The reply of each failure, in the error format the contract writes.

mod event_log;

use event_log::Log;
use seampact_runtime::{
    AbsentMember, ApiContract, DelayHeader, DelayUnit, ErrorContract, ErrorFormat, Failure,
    FailureReply, Issue, Issues, MemberName, ObjectTemplate, OperationContract, RefusalContract,
    RefusalRole, Reply, RequestPart, RequestRefusal, SlotPath, Template, TemplateMember,
    log_unexpected_error,
};
use serde::{Serialize, Serializer, ser};
use serde_json::{Value, json};

const fn member(name: &'static str) -> TemplateMember {
    TemplateMember::new(
        MemberName::Fixed(name),
        Template::Slot(SlotPath::new(name, &[])),
    )
}

static PROBLEM: ErrorFormat = ErrorFormat::new(
    "application/problem+json",
    Template::Object(
        ObjectTemplate::new(&[
            member("title"),
            member("status"),
            member("code"),
            member("nature"),
        ])
        .merging("params"),
    ),
    AbsentMember::Omitted,
);

/// An envelope that keeps the parameters apart and writes what is missing.
static ENVELOPE: ErrorFormat = ErrorFormat::new(
    "application/json",
    Template::Object(ObjectTemplate::new(&[TemplateMember::new(
        MemberName::Fixed("error"),
        Template::Object(ObjectTemplate::new(&[
            member("code"),
            member("title"),
            member("params"),
        ])),
    )])),
    AbsentMember::Null,
);

static INTERNAL: ErrorContract =
    ErrorContract::new("api.internal", 500, "failed").titled("Internal error");
static NOT_FOUND: ErrorContract = ErrorContract::new("api.notFound", 404, "refused");
static TASK_NOT_FOUND: ErrorContract = ErrorContract::new("tasks.notFound", 404, "refused");
static INVALID: ErrorContract = ErrorContract::new("api.invalid", 400, "refused");
static TOO_LARGE: ErrorContract = ErrorContract::new("api.tooLarge", 413, "refused");
static LIMITED: ErrorContract = ErrorContract::new("api.limited", 429, "refused")
    .with_delay_header(DelayHeader::new(
        "Retry-After",
        "retryAfterMs",
        DelayUnit::Seconds,
    ));
static LOCKED: ErrorContract = ErrorContract::new("tasks.locked", 409, "refused").sensitive();

static API: ApiContract =
    ApiContract::new("tasks", &["/v1"], &PROBLEM, &INTERNAL).with_not_found(&NOT_FOUND);
static API_WITHOUT_NOT_FOUND: ApiContract =
    ApiContract::new("tasks", &["/v1"], &PROBLEM, &INTERNAL);

static UPDATE_TASK: OperationContract = OperationContract::new(
    &API,
    "updateTask",
    &PROBLEM,
    &[
        RefusalContract::new(RefusalRole::NotFound, &TASK_NOT_FOUND),
        RefusalContract::new(RefusalRole::SchemaInvalid, &INVALID)
            .with_params(Template::Object(ObjectTemplate::new(&[member("issues")]))),
        RefusalContract::new(RefusalRole::PayloadTooLarge, &TOO_LARGE).with_params(
            Template::Object(ObjectTemplate::new(&[TemplateMember::new(
                MemberName::Fixed("limit"),
                Template::Slot(SlotPath::new("limitBytes", &[])),
            )])),
        ),
    ],
);
static ENVELOPED: OperationContract = OperationContract::new(&API, "listTasks", &ENVELOPE, &[]);

fn header(reply: &Reply, name: &str) -> Option<String> {
    let (_, value) = reply.headers().iter().find(|(sent, _)| *sent == name)?;

    String::from_utf8(value.to_vec()).ok()
}

fn json_body(reply: &Reply) -> Value {
    serde_json::from_slice(reply.body()).unwrap_or(Value::Null)
}

/// The status, media type and body of a reply that no unexpected error is behind.
fn declared(answer: &FailureReply) -> (u16, Option<String>, Value) {
    assert!(answer.unexpected.is_none(), "unexpected {answer:?}");

    (
        answer.reply.status(),
        header(&answer.reply, "content-type"),
        json_body(&answer.reply),
    )
}

#[test]
fn a_declared_code_writes_its_members_and_merges_its_parameters() {
    let answer = UPDATE_TASK.failure_reply(Failure::declared_with(
        &LOCKED,
        &json!({ "lockedBy": "u_1" }),
    ));

    assert_eq!(
        declared(&answer),
        (
            409,
            Some("application/problem+json".to_owned()),
            json!({ "code": "tasks.locked", "status": 409, "nature": "refused", "lockedBy": "u_1" })
        )
    );
    assert_eq!(
        header(&answer.reply, "cache-control").as_deref(),
        Some("no-store")
    );
}

#[test]
fn a_code_without_a_parameter_it_requires_is_the_api_s_500() {
    static FULL: ErrorContract =
        ErrorContract::new("tasks.full", 409, "conflict").with_required_params(&["kind", "limit"]);

    let incomplete = [
        Failure::declared(&FULL),
        Failure::declared_with(&FULL, &json!({ "kind": "channel" })),
    ];

    for (failure, missing) in incomplete.into_iter().zip(["'kind'", "'limit'"]) {
        let answer = UPDATE_TASK.failure_reply(failure);
        let cause = answer.unexpected.expect("a cause").to_string();

        assert_eq!(answer.reply.status(), 500);
        assert!(
            cause.contains("'tasks.full'") && cause.contains(missing),
            "{cause}"
        );
    }

    let complete = Failure::declared_with(&FULL, &json!({ "kind": "channel", "limit": null }));

    assert_eq!(declared(&UPDATE_TASK.failure_reply(complete)).0, 409);
}

#[test]
fn a_format_that_writes_absent_members_says_null() {
    let answer = ENVELOPED.failure_reply(Failure::declared(&NOT_FOUND));

    assert_eq!(
        declared(&answer),
        (
            404,
            Some("application/json".to_owned()),
            json!({ "error": { "code": "api.notFound", "title": null, "params": null } })
        )
    );
    assert_eq!(header(&answer.reply, "cache-control"), None);
}

#[test]
fn a_delay_in_the_parameters_is_repeated_in_its_header() {
    for (params, expected) in [
        (json!({ "retryAfterMs": 1500 }), Some("2")),
        (json!({ "retryAfterMs": 0 }), Some("0")),
        (json!({ "retryAfterMs": -1 }), None),
        (json!({ "retryAfterMs": "1500" }), None),
        (json!({}), None),
        // As JavaScript writes the number, on every server.
        (json!({ "retryAfterMs": -0.0 }), Some("0")),
        (json!({ "retryAfterMs": 1e300 }), Some("1e+297")),
    ] {
        let answer = UPDATE_TASK.failure_reply(Failure::declared_with(&LIMITED, &params));

        assert_eq!(
            header(&answer.reply, "retry-after").as_deref(),
            expected,
            "params {params}"
        );
    }
}

#[test]
fn every_issue_of_a_request_is_reported_up_to_a_hundred() {
    let mut issues = Issues::new();

    for index in 0..150 {
        issues.push(Issue::new(
            RequestPart::Headers,
            format!("/{index}"),
            "minLength",
        ));
    }

    let (status, _, body) = declared(&UPDATE_TASK.failure_reply(issues.into()));

    assert_eq!(status, 400);
    assert_eq!(body["issues"].as_array().map(Vec::len), Some(100));
    assert_eq!(
        body["issues"][99],
        json!({ "in": "header", "pointer": "/99", "rule": "minLength" })
    );
}

/// The pointers of the issues a request with these wrong values reports.
fn reported_pointers(pointers: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut issues = Issues::new();

    for pointer in pointers {
        issues.push(Issue::new(RequestPart::Body, pointer, "type"));
    }

    let (_, _, body) = declared(&UPDATE_TASK.failure_reply(issues.into()));

    body.get("issues")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|issue| issue.get("pointer")?.as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_long_key_over_many_wrong_values_is_reported_once() {
    let long_key = "k".repeat(1024 * 1024);
    let reported = reported_pointers((0..100).map(|index| format!("/{long_key}/{index}")));

    assert_eq!(reported, [format!("/{long_key}/0")]);
}

#[test]
fn the_issues_end_before_their_pointers_pass_64_kib() {
    let pointer = |length: usize| format!("/{}", "k".repeat(length - 1));

    let fits_exactly = [pointer(32 * 1024), pointer(32 * 1024)];
    let one_byte_more = [pointer(32 * 1024), pointer(32 * 1024 + 1), pointer(1)];

    assert_eq!(reported_pointers(fits_exactly.clone()), fits_exactly);
    assert_eq!(
        reported_pointers(one_byte_more),
        [pointer(32 * 1024)],
        "an issue after the end is not kept, however short"
    );
}

#[test]
fn each_refusal_of_step_1_has_its_reply() {
    let malformed = RequestRefusal::Malformed(Issue::new(RequestPart::Body, "", "type"));
    let (status, _, body) = declared(&UPDATE_TASK.failure_reply(malformed.into()));

    assert_eq!(status, 400);
    assert_eq!(
        body["issues"],
        json!([{ "in": "body", "pointer": "", "rule": "type" }])
    );

    let too_large = RequestRefusal::PayloadTooLarge { limit_bytes: 64 };
    let (status, _, body) = declared(&UPDATE_TASK.failure_reply(too_large.into()));

    assert_eq!((status, &body["limit"]), (413, &json!(64)));

    let (status, _, body) =
        declared(&UPDATE_TASK.failure_reply(RequestRefusal::UnknownRoute.into()));

    assert_eq!(
        (status, &body["code"]),
        (404, &json!("api.notFound")),
        "never the 404 of the operation"
    );
}

#[test]
fn a_refusal_the_operation_has_no_code_for_is_unexpected() {
    let answer = UPDATE_TASK.failure_reply(RequestRefusal::UnsupportedMediaType.into());

    assert_eq!(answer.reply.status(), 500);
    assert_eq!(
        answer.unexpected.map(|cause| cause.to_string()).as_deref(),
        Some("operation 'updateTask' declares no unsupportedMediaType code")
    );
}

#[test]
fn the_cause_of_an_unexpected_failure_stays_out_of_the_reply() {
    let answer = UPDATE_TASK.failure_reply(Failure::unexpected("password=hunter2"));

    assert_eq!(
        json_body(&answer.reply),
        json!({ "code": "api.internal", "status": 500, "nature": "failed", "title": "Internal error" })
    );
    assert_eq!(
        answer.unexpected.map(|cause| cause.to_string()).as_deref(),
        Some("password=hunter2")
    );
}

#[test]
fn the_log_of_an_unexpected_failure_names_its_operation_and_cause_but_not_its_path()
-> Result<(), String> {
    let answer = UPDATE_TASK.failure_reply(Failure::unexpected("the database is down"));
    let cause = answer.unexpected.ok_or("the failure has no cause")?;
    let failure = UPDATE_TASK.unexpected_error("PATCH", "/v1/links/a-secret", &cause);
    let log = Log::default();

    tracing::subscriber::with_default(log.clone(), || log_unexpected_error(failure));

    let lines = log.lines();
    let line = lines.first().ok_or("nothing is logged")?;

    for shown in [
        failure.api,
        failure.operation,
        "PATCH",
        "the database is down",
    ] {
        assert!(line.contains(shown), "'{shown}' is not in: {line}");
    }

    assert_eq!(lines.len(), 1);
    assert_eq!(failure.path, "/v1/links/a-secret");
    assert!(!line.contains("a-secret"), "{line}");
    assert!(!format!("{failure:?}").contains("a-secret"));

    Ok(())
}

#[test]
fn parameters_that_are_not_json_are_unexpected() {
    struct Broken;

    impl Serialize for Broken {
        fn serialize<Target: Serializer>(&self, _: Target) -> Result<Target::Ok, Target::Error> {
            Err(ser::Error::custom("broken"))
        }
    }

    let answer = UPDATE_TASK.failure_reply(Failure::declared_with(&LOCKED, &Broken));

    assert_eq!(answer.reply.status(), 500);
    assert!(answer.unexpected.is_some());
}

#[test]
fn a_path_no_route_serves_is_the_api_s_404_under_its_prefixes_only() {
    let reply = API.not_served("/v1/nothing").expect("a path of the api");

    assert_eq!(
        (reply.status(), &json_body(&reply)["code"]),
        (404, &json!("api.notFound"))
    );
    assert_eq!(API.not_served("/health"), None);
    assert_eq!(API.not_served("/v10"), None);
}

#[test]
fn a_contract_without_a_404_answers_a_bare_one() {
    let reply = API_WITHOUT_NOT_FOUND
        .not_served("/v1/nothing")
        .expect("a path of the api");

    for bare in [reply, ENVELOPED.method_not_served()] {
        assert_eq!((bare.status(), bare.body()), (404, b"".as_slice()));
        assert_eq!(header(&bare, "content-type"), None);
    }

    assert_eq!(
        json_body(&UPDATE_TASK.method_not_served())["code"],
        json!("tasks.notFound")
    );
}

#[test]
fn debug_shows_no_parameter_and_no_body() {
    let failure = Failure::declared_with(&LOCKED, &json!({ "secret": "s3cret" }));

    assert!(!format!("{failure:?} {failure}").contains("s3cret"));

    let answer = UPDATE_TASK.failure_reply(failure);

    assert!(!format!("{answer:?}").contains("s3cret"));
}
