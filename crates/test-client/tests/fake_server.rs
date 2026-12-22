//! The fake server and the driver protocol, driven by a driver written over a plain socket.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a helper fails the test as the test would"
)]

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::TcpStream;

use camino::Utf8PathBuf;
use seampact_json::{JsonValue, stringify_json};
use seampact_test_client::{
    ClientSession, FakeServer, ReferenceContract, RunOptions, embedded_case_values,
};
use seampact_test_harness::{CaseOutcome, SuiteProfile, SuiteReport};
use serde_json::{Value, json};

const TASK_PATH: &str = "/v1/channels/c1/tasks/t%201";

fn item() -> Value {
    json!({
        "taskId": "t1", "title": "First", "state": "open", "version": 1,
        "createdAt": "2026-12-01T09:00:00Z"
    })
}

fn get_task_step() -> Value {
    json!({
        "call": {
            "api": "tasks", "operation": "getTask",
            "clientHeaders": { "authorization": "Bearer {{userToken}}" },
            "input": { "path": { "channelId": "c1", "taskId": "t 1" } }
        },
        "request": {
            "method": "GET", "path": TASK_PATH,
            "headers": { "authorization": { "equals": "Bearer {{userToken}}" } }
        },
        "response": { "status": 200, "shape": "item", "body": item() },
        "outcome": { "kind": "ok", "status": 200, "body": item() }
    })
}

fn unsent_step() -> Value {
    json!({
        "call": { "api": "tasks", "operation": "getTask" },
        "request": null,
        "outcome": { "kind": "failed" }
    })
}

fn case(id: &str, extra: &Value, steps: &[Value]) -> (Utf8PathBuf, JsonValue) {
    let mut case = json!({
        "id": id, "title": "A case", "checks": [], "profiles": ["default"], "steps": steps
    });

    for (name, value) in extra.as_object().unwrap() {
        case[name] = value.clone();
    }

    (
        Utf8PathBuf::from(format!("cases/{id}.json")),
        serde_json::from_value(case).unwrap(),
    )
}

fn started(cases: &[(Utf8PathBuf, JsonValue)], apis: &[&str]) -> FakeServer {
    let contract = ReferenceContract::compile(&SuiteProfile::Default).unwrap();
    let options = RunOptions {
        target: "fetch".to_owned(),
        apis: apis.iter().map(|&api| api.to_owned()).collect(),
    };

    FakeServer::start(ClientSession::plan(&contract, cases, options).unwrap()).unwrap()
}

/// The status, the head and the body of the answer to the bytes `request`.
fn exchange(server: &FakeServer, request: &str) -> (u16, String, String) {
    let address = server.url().replace("http://", "");
    let mut stream = TcpStream::connect(address).unwrap();
    let mut answer = String::new();

    stream.write_all(request.as_bytes()).unwrap();
    stream.read_to_string(&mut answer).unwrap();

    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();

    (status, head.to_owned(), body.to_owned())
}

fn send(
    server: &FakeServer,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String, String) {
    let mut lines = String::new();

    for (name, value) in headers {
        writeln!(lines, "{name}: {value}\r").unwrap();
    }

    exchange(
        server,
        &format!(
            "{method} {target} HTTP/1.1\r\nhost: x\r\n{lines}content-length: {}\r\n\r\n{body}",
            body.len()
        ),
    )
}

fn served_steps(server: &FakeServer) -> Vec<Value> {
    let (status, _, body) = send(server, "GET", "/__seampact/client/steps", &[], "");
    let listed: Value = serde_json::from_str(&body).unwrap();

    assert_eq!(status, 200);

    listed["steps"].as_array().unwrap().clone()
}

fn post(server: &FakeServer, step: &str, outcome: &Value) -> u16 {
    let body = json!({ "step": step, "outcome": outcome }).to_string();

    send(server, "POST", "/__seampact/client/outcome", &[], &body).0
}

/// The request the step `get_task_step` expects.
fn send_get_task(server: &FakeServer) -> (u16, String, String) {
    send(
        server,
        "GET",
        TASK_PATH,
        &[("Authorization", "Bearer seampact-user-token")],
        "",
    )
}

fn report_of(server: FakeServer) -> SuiteReport {
    server.stop().unwrap().into_report()
}

/// The failures of the one case of the report.
fn failures_of(report: &SuiteReport) -> String {
    report.cases()[0].failures().join("\n")
}

fn ok_outcome() -> Value {
    json!({ "kind": "ok", "status": 200, "body": item() })
}

#[test]
fn a_run_that_sends_and_posts_what_the_case_says_passes() {
    let server = started(
        &[case("a", &json!({}), &[get_task_step(), unsent_step()])],
        &["tasks"],
    );
    let steps = served_steps(&server);

    assert_eq!(steps[0]["id"], "a/0");
    assert_eq!(
        steps[0]["clientHeaders"]["authorization"],
        "Bearer seampact-user-token"
    );
    assert!(steps[0].get("request").is_none() && steps[0].get("outcome").is_none());

    let (status, head, body) = send_get_task(&server);

    assert_eq!(status, 200);
    assert!(head.contains("content-type: application/json"), "{head}");
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), item());
    assert_eq!(post(&server, "a/0", &ok_outcome()), 204);
    assert_eq!(
        post(
            &server,
            "a/1",
            &json!({ "kind": "failed", "reason": "boom" })
        ),
        204
    );

    let report = report_of(server);

    assert_eq!(
        report.count(CaseOutcome::Passed),
        1,
        "{}",
        stringify_json(&report.to_json())
    );
}

#[test]
fn a_wrong_request_and_a_wrong_outcome_are_both_listed() {
    let server = started(&[case("a", &json!({}), &[get_task_step()])], &["tasks"]);

    served_steps(&server);

    let (status, _, body) = send(&server, "POST", "/v1/elsewhere?x=1", &[], "{}");

    // The step's response is still sent.
    assert_eq!(status, 200);
    assert!(body.contains("First"), "{body}");
    post(&server, "a/0", &json!({ "kind": "ok", "status": 201 }));

    let failures = failures_of(&report_of(server));

    for expected in [
        "step 0: the method is POST, expected GET",
        "the path is /v1/elsewhere",
        "the query of /v1/elsewhere?x=1 is not expected: no query",
        "header 'authorization' is absent",
        "the request has a body, expected none",
        "the outcome is {\"kind\":\"ok\",\"status\":201}",
    ] {
        assert!(failures.contains(expected), "no '{expected}' in {failures}");
    }
}

#[test]
fn a_missing_outcome_fails_the_case_and_so_does_a_request_that_never_came() {
    let server = started(
        &[
            case("a", &json!({}), &[get_task_step()]),
            case("b", &json!({}), &[get_task_step()]),
        ],
        &["tasks"],
    );

    post(&server, "a/0", &ok_outcome());

    let report = report_of(server);

    assert!(
        failures_of(&report).contains("no request arrived"),
        "{report:?}"
    );
    assert!(report.cases()[1].failures()[0].contains("no outcome was posted"));
}

#[test]
fn a_second_request_and_a_request_that_may_not_arrive_fail_the_step() {
    let server = started(
        &[case("a", &json!({}), &[get_task_step(), unsent_step()])],
        &["tasks"],
    );

    send_get_task(&server);
    send_get_task(&server);
    post(&server, "a/0", &ok_outcome());

    let (status, _, _) = send_get_task(&server);

    assert_eq!(status, 500);
    post(&server, "a/1", &json!({ "kind": "failed", "reason": "" }));

    let failures = failures_of(&report_of(server));

    assert!(failures.contains("step 0: a second request"), "{failures}");
    assert!(
        failures.contains("step 1: the client sent GET"),
        "{failures}"
    );
    assert!(failures.contains("step 1: the outcome is"), "{failures}");
}

#[test]
fn an_outcome_out_of_turn_and_an_unreadable_request_fail_the_running_step() {
    let server = started(&[case("a", &json!({}), &[get_task_step()])], &["tasks"]);

    assert_eq!(post(&server, "a/9", &ok_outcome()), 400);
    assert_eq!(exchange(&server, "GARBAGE\r\n\r\n").0, 400);
    assert_eq!(send(&server, "GET", "/__seampact/nothing", &[], "").0, 404);

    let failures = failures_of(&report_of(server));

    for expected in [
        "out of turn",
        "'GARBAGE' is no request line",
        "no GET /__seampact/nothing",
    ] {
        assert!(failures.contains(expected), "no '{expected}' in {failures}");
    }
}

#[test]
fn refused_cases_are_reported_with_their_reason_and_their_steps_are_not_served() {
    let mut paged_step = get_task_step();
    paged_step["call"]["api"] = json!("tasksPaging");
    paged_step["call"]["operation"] = json!("listChanges");

    let server = started(
        &[
            case(
                "needs",
                &json!({ "needs": ["cookie-csrf"] }),
                &[get_task_step()],
            ),
            case(
                "other-api",
                &json!({ "apis": ["tasksPaging"] }),
                &[paged_step],
            ),
            case(
                "other-target",
                &json!({ "targets": ["axios"] }),
                &[get_task_step()],
            ),
            case("unsupported", &json!({}), &[get_task_step()]),
        ],
        &["tasks"],
    );

    assert_eq!(served_steps(&server).len(), 1);
    post(&server, "unsupported/0", &json!({ "kind": "unsupported" }));

    let report = report_of(server);
    let written = stringify_json(&report.to_json());

    assert_eq!(report.count(CaseOutcome::Refused), 4, "{written}");

    for reason in [
        "the case needs cookie-csrf",
        "the run does not generate the api tasksPaging",
        "the case applies only to axios",
        "the client cannot call tasks.getTask",
    ] {
        assert!(written.contains(reason), "no '{reason}' in {written}");
    }
}

#[test]
fn a_fault_of_a_run_without_a_step_is_kept() {
    let server = started(
        &[case(
            "needs",
            &json!({ "needs": ["cookie-csrf"] }),
            &[get_task_step()],
        )],
        &["tasks"],
    );

    assert_eq!(send_get_task(&server).0, 500);

    let session = server.stop().unwrap();

    assert!(session.faults_without_a_step()[0].contains("the client sent GET"));
}

#[test]
fn every_embedded_case_plans_against_the_reference() {
    let values = embedded_case_values().unwrap();
    let server = started(
        &values,
        &["tasks", "tasksService", "tasksResponses", "tasksPaging"],
    );

    assert!(served_steps(&server).len() >= values.len());

    let report = report_of(server);

    assert_eq!(report.count(CaseOutcome::Failed), values.len());
}
