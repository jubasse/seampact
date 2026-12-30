// Runs the generated operation functions on whole requests. A test module of `validate` holds this file, since the
// functions are not public. The issues and their order are those `validateRequest` of the Node servers gave for the
// same requests of the same contract, but for the several unknown keys of one object: Node keeps the order sent, and
// this server the alphabetical one (ADR 0033).

use std::error::Error;
use std::fmt::Debug;

use ::seampact_runtime::{
    BodyContract, DecodedRequest, Headers, Issue, Issues, ParameterRule, PathSegment, PathTemplate,
    RawBody, RequestContract, RequestPart, ScalarDecoding, WireDecoding,
};
use serde_json::{Value, json};

use super::{health, purge_task, search_tasks, update_task};
use super::{operations, schemas};

use RequestPart::{Body, Path, Query};

const ID: &str = "0190b2a4-7c1e-7000-8000-000000000001";
const KEY: &[(&str, &str)] = &[("idempotency-key", "k")];

const fn text(name: &'static str) -> ParameterRule {
    ParameterRule::new(name, WireDecoding::One(ScalarDecoding::Text))
}

const JSON_BODY: BodyContract =
    BodyContract::new("application/json", 1024 * 1024, RawBody::Dropped);
const HEADERS: &[ParameterRule] = &[
    text("authorization"),
    text("x-csrf-token"),
    text("idempotency-key"),
];
const ONE_TASK: PathTemplate = PathTemplate::new(&[
    PathSegment::Literal("channels"),
    PathSegment::Parameter(text("channelId")),
    PathSegment::Literal("tasks"),
    PathSegment::Parameter(text("taskId")),
]);
const CHANNEL_SEARCH: PathTemplate = PathTemplate::new(&[
    PathSegment::Literal("channels"),
    PathSegment::Parameter(text("channelId")),
    PathSegment::Literal("search"),
]);

const WRITE_TASK: RequestContract = RequestContract::new(ONE_TASK)
    .with_headers(HEADERS)
    .with_body(JSON_BODY);
const SEARCH: RequestContract = RequestContract::new(CHANNEL_SEARCH)
    .with_query(&[
        text("starting_after"),
        text("ending_before"),
        ParameterRule::new("limit", WireDecoding::One(ScalarDecoding::Number)),
    ])
    .with_headers(HEADERS)
    .with_body(JSON_BODY);
const HEALTH: RequestContract =
    RequestContract::new(PathTemplate::new(&[PathSegment::Literal("health")]));

fn request(
    contract: &RequestContract,
    (path, query): (&str, &str),
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> Result<DecodedRequest, Box<dyn Error>> {
    let content_type = body.as_ref().map(|_| ("content-type", "application/json"));
    let headers: Headers = headers.iter().copied().chain(content_type).collect();
    let bytes = body.map(|body| body.to_string()).unwrap_or_default();

    Ok(contract
        .open(path, query, &headers)?
        .decode_body(bytes.as_bytes())?)
}

fn task_path(channel_id: &str, task_id: &str) -> String {
    format!("/channels/{channel_id}/tasks/{task_id}")
}

fn search_path(channel_id: &str) -> String {
    format!("/channels/{channel_id}/search")
}

#[track_caller]
fn assert_refused<Input: Debug + PartialEq>(
    answer: Result<Input, Issues>,
    expected: &[(RequestPart, &str, &'static str)],
) {
    let mut issues = Issues::new();

    for (part, pointer, rule) in expected {
        issues.push(Issue::new(*part, *pointer, *rule));
    }

    assert_eq!(answer, Err(issues));
}

#[test]
fn a_task_update_is_refused_for_each_faulty_part() -> Result<(), Box<dyn Error>> {
    let bad_path = task_path("one", "two");
    let body = json!({ "state": "gone", "other": 1, "title": "" });
    let all = request(&WRITE_TASK, (&bad_path, "other=1"), &[], Some(body))?;

    assert_refused(
        update_task(&all),
        &[
            (Path, "/channelId", "format"),
            (Path, "/taskId", "format"),
            (Query, "/other", "unknownKeys"),
            (RequestPart::Headers, "/idempotency-key", "required"),
            (Body, "/title", "minLength"),
            (Body, "/state", "enum"),
            (Body, "/expectedVersion", "required"),
            (Body, "/other", "unknownKeys"),
        ],
    );

    let list = request(&WRITE_TASK, (&bad_path, ""), KEY, Some(json!([])))?;

    assert_refused(
        update_task(&list),
        &[
            (Path, "/channelId", "format"),
            (Path, "/taskId", "format"),
            (Body, "", "type"),
        ],
    );

    let no_body = request(&WRITE_TASK, (&task_path(ID, ID), "other=1"), &[], None)?;

    assert_refused(
        update_task(&no_body),
        &[
            (Query, "/other", "unknownKeys"),
            (RequestPart::Headers, "/idempotency-key", "required"),
            (Body, "", "required"),
        ],
    );

    Ok(())
}

#[test]
fn a_hook_s_proof_and_subject_are_read_without_the_rest_of_the_request()
-> Result<(), Box<dyn Error>> {
    let read_proof = operations::PurgeTaskInput::read_proof_to_decide_rule_recent_auth;
    let read_subject = operations::UpdateTaskPath::read_task_id;
    let with_body = |body: Value| {
        request(
            &WRITE_TASK,
            (&task_path("one", ID), "other=1"),
            &[],
            Some(body),
        )
    };
    let sent = with_body(json!({ "other": 1, "reauthToken": "fresh" }))?;

    assert_eq!(read_proof(&sent), Ok("fresh".to_owned()));
    assert_eq!(read_subject(&sent), Ok(ID.to_owned()));
    assert_refused(
        read_proof(&with_body(json!({ "other": 1 }))?),
        &[(Body, "/reauthToken", "required")],
    );
    assert_refused(
        read_proof(&with_body(json!({ "reauthToken": "" }))?),
        &[(Body, "/reauthToken", "minLength")],
    );
    assert_refused(read_proof(&with_body(json!([]))?), &[(Body, "", "type")]);

    Ok(())
}

#[test]
fn a_task_purge_checks_the_proof_beside_the_members_of_its_body() -> Result<(), Box<dyn Error>> {
    let body = json!({ "other": 1, "reauthToken": "", "title": "", "effort": -1 });
    let all = request(
        &WRITE_TASK,
        (&task_path("one", "two"), "other=1"),
        &[],
        Some(body),
    )?;

    assert_refused(
        purge_task(&all),
        &[
            (Path, "/channelId", "format"),
            (Path, "/taskId", "format"),
            (Query, "/other", "unknownKeys"),
            (RequestPart::Headers, "/idempotency-key", "required"),
            (Body, "/title", "minLength"),
            (Body, "/effort", "minimum"),
            (Body, "/reauthToken", "minLength"),
            (Body, "/other", "unknownKeys"),
        ],
    );

    let path = task_path(ID, ID);
    let no_proof = request(&WRITE_TASK, (&path, ""), KEY, Some(json!({ "other": 1 })))?;

    assert_refused(
        purge_task(&no_proof),
        &[
            (Body, "/title", "required"),
            (Body, "/reauthToken", "required"),
            (Body, "/other", "unknownKeys"),
        ],
    );

    for body in [json!([]), json!(null)] {
        let not_an_object = request(&WRITE_TASK, (&path, ""), KEY, Some(body))?;

        assert_refused(purge_task(&not_an_object), &[(Body, "", "type")]);
    }

    Ok(())
}

#[test]
fn a_search_refuses_two_cursors_after_every_other_issue() -> Result<(), Box<dyn Error>> {
    let query = "starting_after=a&ending_before=b&limit=101&other=1";
    let body = json!({ "states": ["gone"], "other": 1 });
    let all = request(&SEARCH, (&search_path("one"), query), &[], Some(body))?;

    assert_refused(
        search_tasks(&all),
        &[
            (Path, "/channelId", "format"),
            (Query, "/limit", "maximum"),
            (Query, "/other", "unknownKeys"),
            (Body, "/states/0", "enum"),
            (Body, "/other", "unknownKeys"),
            (Query, "/ending_before", "exclusiveCursors"),
        ],
    );

    // An empty cursor is a cursor sent.
    for query in [
        "starting_after=a&ending_before=b",
        "starting_after=&ending_before=",
    ] {
        let both = request(&SEARCH, (&search_path(ID), query), &[], Some(json!({})))?;

        assert_refused(
            search_tasks(&both),
            &[(Query, "/ending_before", "exclusiveCursors")],
        );
    }

    let one = request(
        &SEARCH,
        (&search_path(ID), "ending_before=b"),
        &[],
        Some(json!({})),
    )?;
    let expected = operations::SearchTasksInput {
        path: operations::SearchTasksPath {
            channel_id: ID.to_owned(),
        },
        query: operations::SearchTasksQuery {
            starting_after: None,
            ending_before: Some("b".to_owned()),
            limit: None,
        },
        body: schemas::TaskQuery {
            text: None,
            states: None,
        },
    };

    assert_eq!(search_tasks(&one), Ok(expected));

    Ok(())
}

#[test]
fn health_refuses_each_query_parameter_in_alphabetical_order() -> Result<(), Box<dyn Error>> {
    let sent = request(&HEALTH, ("/health", "b=1&a=2"), &[], None)?;

    assert_refused(
        health(&sent),
        &[(Query, "/a", "unknownKeys"), (Query, "/b", "unknownKeys")],
    );

    Ok(())
}

#[test]
fn a_valid_request_gives_the_input_of_its_operation() -> Result<(), Box<dyn Error>> {
    let path = task_path(ID, ID);
    let headers = [("authorization", "Bearer t"), ("idempotency-key", "k")];

    let body = json!({ "title": "Paint", "state": "done", "effort": 3, "expectedVersion": 4 });
    let update = request(&WRITE_TASK, (&path, ""), &headers, Some(body))?;
    let expected = operations::UpdateTaskInput {
        path: operations::UpdateTaskPath {
            channel_id: ID.to_owned(),
            task_id: ID.to_owned(),
        },
        headers: operations::UpdateTaskHeaders {
            idempotency_key: "k".to_owned(),
        },
        body: schemas::UpdateTask {
            title: Some("Paint".to_owned()),
            state: Some(schemas::TaskState::Done),
            effort: Some(3),
            expected_version: 4,
        },
    };

    assert_eq!(update_task(&update), Ok(expected));

    let body = json!({ "title": "a", "effort": 2, "reauthToken": "t" });
    let purge = request(&WRITE_TASK, (&path, ""), &headers, Some(body))?;
    let expected = operations::PurgeTaskInput {
        path: operations::PurgeTaskPath {
            channel_id: ID.to_owned(),
            task_id: ID.to_owned(),
        },
        headers: operations::PurgeTaskHeaders {
            idempotency_key: "k".to_owned(),
        },
        body: schemas::CreateTask {
            title: "a".to_owned(),
            effort: Some(2),
        },
    };

    assert_eq!(purge_task(&purge), Ok(expected));

    let body = json!({ "text": "a", "states": ["open", "done"] });
    let query = "starting_after=a&limit=100";
    let search = request(&SEARCH, (&search_path(ID), query), &[], Some(body))?;
    let expected = operations::SearchTasksInput {
        path: operations::SearchTasksPath {
            channel_id: ID.to_owned(),
        },
        query: operations::SearchTasksQuery {
            starting_after: Some("a".to_owned()),
            ending_before: None,
            limit: Some(100),
        },
        body: schemas::TaskQuery {
            text: Some("a".to_owned()),
            states: Some(vec![schemas::TaskState::Open, schemas::TaskState::Done]),
        },
    };

    assert_eq!(search_tasks(&search), Ok(expected));

    let empty = request(&HEALTH, ("/health", ""), &[], None)?;

    assert_eq!(health(&empty), Ok(operations::HealthInput {}));

    Ok(())
}
