//! The runner against a scripted server: what it sends, in which order, and what it reports.

#![allow(clippy::unwrap_used, reason = "test helpers unwrap their own inputs")]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
use camino::Utf8Path;
use flate2::read::MultiGzDecoder;
use seampact_json::JsonValue;
use seampact_test_harness::{CaseOutcome, SuiteProfile};
#[cfg(unix)]
use seampact_test_server::{AppCommand, run_suite_with_variant_apps};
use seampact_test_server::{
    InputRulePointers, ServerCase, ServerSuiteError, SuiteCredentials, SuiteRun, run_suite,
};

/// What the server saw, one entry per request: `<METHOD> <path> <headers and body>`.
type Seen = Arc<Mutex<Vec<String>>>;

const HELD_REQUEST_WAIT: Duration = Duration::from_secs(5);

fn respond(mut stream: &TcpStream, status: &str, headers: &str, body: &str) {
    let answer = format!(
        "HTTP/1.1 {status}\r\n{headers}content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );

    stream.write_all(answer.as_bytes()).unwrap();
}

fn serve(stream: &TcpStream, seen: &Seen) {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).unwrap();

    let mut head = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();

        if line.trim().is_empty() {
            break;
        }

        head.push_str(&line.to_ascii_lowercase());
    }

    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .map_or(0, |value| value.trim().parse().unwrap());
    let mut raw_body = vec![0; length];
    reader.read_exact(&mut raw_body).unwrap();

    let body = if head.contains("content-encoding: gzip") {
        let mut text = String::new();
        MultiGzDecoder::new(raw_body.as_slice())
            .read_to_string(&mut text)
            .unwrap();

        text
    } else {
        String::from_utf8(raw_body).unwrap()
    };
    let mut words = request_line.split(' ');
    let (method, path) = (words.next().unwrap(), words.next().unwrap());

    seen.lock()
        .unwrap()
        .push(format!("{method} {path}\n{head}{body}"));

    let released = || {
        seen.lock()
            .unwrap()
            .iter()
            .any(|entry| entry.starts_with("GET /release"))
    };

    match path {
        "/__seampact/script" => respond(stream, "204 No Content", "", ""),
        "/__seampact/hook-calls" => {
            let was_asked_to_hold = seen
                .lock()
                .unwrap()
                .iter()
                .any(|entry| entry.starts_with("GET /held"));
            let calls = if was_asked_to_hold {
                r#"{"hook":"authenticate","operation":"tasks.getTask"}"#
            } else {
                ""
            };

            respond(stream, "200 OK", "", &format!(r#"{{"calls":[{calls}]}}"#));
        }
        "/held" => {
            let deadline = Instant::now() + HELD_REQUEST_WAIT;

            while !released() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }

            let status = if released() {
                "200 OK"
            } else {
                "504 Gateway Timeout"
            };

            respond(stream, status, "", "{}");
        }
        _ => respond(
            stream,
            "200 OK",
            "x-next: </tasks?cursor=two>; rel=\"next\"\r\n",
            r#"{"id":"first","title":"a"}"#,
        ),
    }
}

fn scripted_server() -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Seen::default();
    let shared = Arc::clone(&seen);

    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let shared = Arc::clone(&shared);

            thread::spawn(move || serve(&stream, &shared));
        }
    });

    (base_url, seen)
}

fn case(id: &str, members: &str) -> ServerCase {
    let text = format!(
        r#"{{"id":"{id}","title":"A case","checks":["CHK-001"],"profiles":["default"],{members}}}"#
    );
    let value: JsonValue = serde_json::from_str(&text).unwrap();

    ServerCase::read(&value, id).unwrap()
}

fn run(
    base_url: &str,
    refusals: &BTreeMap<String, String>,
    cases: &[ServerCase],
) -> Result<seampact_test_harness::SuiteReport, ServerSuiteError> {
    run_suite(
        &SuiteRun {
            base_url,
            target: "stub",
            profile: &SuiteProfile::Default,
            credentials: &SuiteCredentials::reference(),
            input_rule_pointers: &InputRulePointers::default(),
            reader: None,
            refusals,
            request_timeout: Duration::from_secs(10),
        },
        cases,
    )
}

#[test]
fn a_case_is_sent_as_written_and_its_held_request_released_by_a_later_step() {
    let (base_url, seen) = scripted_server();
    let held = case(
        "sent-as-written",
        r#""steps":[
          {"request":{"method":"GET","path":"/held"},"background":true,"expect":{"status":200}},
          {"waitForHookCall":{"hook":"authenticate","operation":"tasks.getTask"},
           "request":{"method":"GET","path":"/release"},"expect":{"status":200}},
          {"request":{"method":"POST","path":"/tasks","query":{"tag":"a b","size":2},
            "headers":{"host":"evil.example","authorization":"Bearer {{userToken}}"},
            "body":{"key":"{{uuid:one}}","title":"long enough to split"},
            "compress":"gzip","compressedMembers":2,
            "sign":{"scheme":"stripe-v1","header":"stripe-signature","secret":"{{stripeSecret}}"}},
           "capture":{"next":{"header":"x-next","pattern":"<([^>]+)>"},"taskId":{"body":"/id"}},
           "expect":{"status":200,"body":{"id":"{{taskId}}"}}},
          {"request":{"method":"GET","path":"{{next}}"},"expect":{"status":200}}
        ],
        "hookCalls":[{"hook":"authenticate","operation":"tasks.getTask"}]"#,
    );

    let report = run(&base_url, &BTreeMap::new(), &[held]).unwrap();

    assert_eq!(report.cases()[0].failures(), Vec::<String>::new());

    let seen = seen.lock().unwrap();
    let sent = seen.iter().find(|entry| entry.starts_with("POST")).unwrap();

    for expected in [
        "POST /tasks?tag=a+b&size=2\n",
        "host: evil.example\r\n",
        "authorization: bearer seampact-user-token\r\n",
        "content-type: application/json\r\n",
        "content-encoding: gzip\r\n",
        "stripe-signature: t=",
        r#""title":"long enough to split""#,
    ] {
        assert!(sent.contains(expected), "{expected:?} not in {sent}");
    }

    assert_eq!(sent.matches("host:").count(), 1, "{sent}");
    assert!(
        seen.iter()
            .any(|entry| entry.starts_with("GET /tasks?cursor=two\n"))
    );
}

#[test]
fn mismatches_name_their_step_and_refused_cases_are_not_sent() {
    let (base_url, seen) = scripted_server();
    let failing = case(
        "failing",
        r#""steps":[{"title":"read it","request":{"method":"GET","path":"/tasks"},
          "capture":{"missing":{"body":"/nothing"}},"expect":{"status":201}}]"#,
    );
    let refused = case(
        "refused",
        r#""steps":[{"request":{"method":"GET","path":"/never"},"expect":{"status":200}}]"#,
    );
    let refusals = BTreeMap::from([("refused".to_owned(), "not served".to_owned())]);

    let report = run(&base_url, &refusals, &[failing, refused]).unwrap();

    assert_eq!(
        report.cases()[0].failures(),
        [
            r#"step 0 (read it): capture 'missing': the response holds no {"body":"/nothing"}"#,
            r#"step 0 (read it): status 200, expected 201; body: {"id":"first","title":"a"}"#,
        ]
    );
    assert_eq!(report.cases()[1].outcome(), CaseOutcome::Refused);
    assert!(
        !seen
            .lock()
            .unwrap()
            .iter()
            .any(|entry| entry.contains("/never"))
    );
}

#[test]
fn a_refusal_of_a_case_the_run_does_not_hold_is_an_error() {
    let refusals = BTreeMap::from([("gone".to_owned(), "stale".to_owned())]);

    let error = run("http://127.0.0.1:1", &refusals, &[]).unwrap_err();

    assert_eq!(
        error.to_string(),
        "refusals name cases this run does not hold: gone"
    );
}

#[cfg(unix)]
fn run_with_variant_app(
    base_url: &str,
    script: &str,
    cases: &[ServerCase],
) -> Result<seampact_test_harness::SuiteReport, ServerSuiteError> {
    let arguments = ["-c".to_owned(), script.to_owned()];
    let refusals = BTreeMap::new();

    run_suite_with_variant_apps(
        &SuiteRun {
            base_url,
            target: "stub",
            profile: &SuiteProfile::Default,
            credentials: &SuiteCredentials::reference(),
            input_rule_pointers: &InputRulePointers::default(),
            reader: None,
            refusals: &refusals,
            request_timeout: Duration::from_secs(10),
        },
        cases,
        &AppCommand {
            program: "sh",
            arguments: &arguments,
            working_directory: Utf8Path::new("."),
            start_timeout: Duration::from_secs(20),
        },
    )
}

#[cfg(unix)]
#[test]
fn a_variant_app_case_is_sent_to_the_app_started_with_its_variant_and_keeps_its_place() {
    let (main_url, main_seen) = scripted_server();
    let (variant_url, variant_seen) = scripted_server();
    let step = |path: &str| {
        format!(
            r#""steps":[{{"request":{{"method":"GET","path":"{path}"}},"expect":{{"status":200}}}}]"#
        )
    };
    let cases = [
        case("mount-mismatch-refused-at-first-request", &step("/mounted")),
        case("on-the-server", &step("/tasks")),
    ];
    let script = format!(
        r#"[ "$SEAMPACT_SUITE_BOOT_VARIANT" = mount-mismatch ] || exit 1
echo starting >&2
echo 'seampact-suite: serving {variant_url}'
exec sleep 60"#
    );

    let report = run_with_variant_app(&main_url, &script, &cases).unwrap();

    let ids: Vec<&str> = report
        .cases()
        .iter()
        .map(seampact_test_harness::CaseResult::id)
        .collect();
    assert_eq!(
        ids,
        ["mount-mismatch-refused-at-first-request", "on-the-server"]
    );
    assert_eq!(report.count(CaseOutcome::Passed), 2);

    let asked_for = |seen: &Seen, path: &str| {
        seen.lock()
            .unwrap()
            .iter()
            .any(|entry| entry.starts_with(&format!("GET {path}\n")))
    };
    assert!(asked_for(&variant_seen, "/mounted"));
    assert!(!asked_for(&main_seen, "/mounted"));
    assert!(asked_for(&main_seen, "/tasks"));
}

#[cfg(unix)]
#[test]
fn a_variant_app_that_exits_before_it_serves_stops_the_run_with_its_output() {
    let (base_url, _) = scripted_server();
    let cases = [case(
        "mount-mismatch-refused-at-first-request",
        r#""steps":[{"request":{"method":"GET","path":"/"},"expect":{"status":200}}]"#,
    )];

    let failed = run_with_variant_app(&base_url, "echo 'no port free' >&2; exit 3", &cases);

    assert_eq!(
        failed.unwrap_err().to_string(),
        "the 'mount-mismatch' app exited with 3 before it served; output: no port free\n"
    );
}
