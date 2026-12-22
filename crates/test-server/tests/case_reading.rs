//! How a server case file is read: what is kept and what is refused, by its pointer.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a helper fails the test as the test would"
)]

use camino::Utf8PathBuf;
use seampact_json::JsonValue;
use seampact_test_harness::{HeaderCheck, read_case_files};
use seampact_test_server::{
    BootExpectation, BootVariant, CaptureSource, CaseBody, CaseStep, RequestStep, ServerCase,
    StepTiming,
};
use serde_json::{Value, json};

const BODY_MEMBERS: [&str; 4] = ["script", "steps", "hookCalls", "boot"];

fn read(case: &Value) -> Result<ServerCase, String> {
    let parsed: JsonValue = serde_json::from_str(&case.to_string()).unwrap();

    ServerCase::read(&parsed, "case.json").map_err(|error| error.to_string())
}

fn case_with(overrides: &Value) -> Value {
    let mut case = json!({
        "id": "health-answers",
        "title": "Health answers",
        "checks": ["CHK-012"],
        "profiles": ["default"],
        "steps": [{ "request": { "method": "GET", "path": "/v1/health" }, "expect": { "status": 200 } }],
    });

    merge(&mut case, overrides);

    case
}

fn case_with_step(request: &Value, expect: &Value) -> Value {
    let mut full_request = json!({ "method": "GET", "path": "/" });
    let mut full_expect = json!({ "status": 200 });

    merge(&mut full_request, request);
    merge(&mut full_expect, expect);

    case_with(&json!({ "steps": [{ "request": full_request, "expect": full_expect }] }))
}

fn case_with_step_member(member: &str, value: &Value) -> Value {
    let mut case = case_with(&json!({}));

    case["steps"][0][member] = value.clone();

    case
}

fn case_with_script(script: &Value) -> Value {
    case_with(&json!({ "script": script }))
}

fn boot_case(boot: &Value, overrides: &Value) -> Value {
    let mut case = json!({
        "id": "missing-decider-refused",
        "title": "Refused",
        "checks": ["CHK-062"],
        "profiles": ["boot"],
        "boot": boot,
    });

    merge(&mut case, overrides);

    case
}

fn merge(target: &mut Value, members: &Value) {
    for (name, value) in members.as_object().unwrap() {
        target[name] = value.clone();
    }
}

fn only_request_step(case: &ServerCase) -> &RequestStep {
    let CaseBody::Http(http) = &case.body else {
        panic!("not an http case")
    };
    let [CaseStep::Request(step)] = http.steps.as_slice() else {
        panic!("not one request step")
    };

    step
}

#[track_caller]
fn assert_refused(case: &Value, expected: &str) {
    let error = read(case).expect_err(expected);

    assert!(
        error.contains(expected),
        "{error}\ndoes not hold {expected}"
    );
}

#[test]
fn a_step_keeps_what_it_sends_captures_and_expects() {
    let case = read(&case_with(&json!({ "steps": [{
        "title": "create",
        "request": {
            "method": "POST",
            "path": "/v1/tasks",
            "body": { "title": "Write" },
            "compress": "gzip",
            "compressedMembers": 2,
            "sign": { "scheme": "stripe-v1", "header": "stripe-signature", "secret": "s" },
        },
        "capture": {
            "taskId": { "body": "/taskId" },
            "raw": { "bodyText": true },
            "cursor": { "header": "link", "pattern": "cursor=([^&>]+)" },
        },
        "expect": {
            "status": 201,
            "headers": {
                "link": { "contains": ["rel=\"next\""] },
                "etag": { "equals": "\"1\"" },
                "vary": { "excludes": "origin" },
                "allow": { "absent": true },
            },
        },
    }] })))
    .unwrap();
    let step = only_request_step(&case);
    let body = step.request.body.as_ref().unwrap();
    let StepTiming::InOrder { captures } = &step.timing else {
        panic!("not in order")
    };

    assert_eq!(body.compression.as_ref().unwrap().members, Some(2));
    assert_eq!(step.request.sign.as_ref().unwrap().age_seconds, 0);
    assert_eq!(
        captures
            .iter()
            .map(|capture| capture.name.as_str())
            .collect::<Vec<_>>(),
        ["taskId", "raw", "cursor"]
    );
    assert!(
        matches!(&captures[2].source, CaptureSource::Header { header, .. } if header == "link")
    );
    let [
        (_, HeaderCheck::Contains(parts)),
        (_, HeaderCheck::Equals(etag)),
        (_, HeaderCheck::Excludes(excluded)),
        (_, HeaderCheck::Absent),
    ] = step.expect.headers.as_slice()
    else {
        panic!("not the four checks in order: {:?}", step.expect.headers)
    };

    assert_eq!(parts, &["rel=\"next\""]);
    assert_eq!((etag.as_str(), excluded.as_str()), ("\"1\"", "origin"));
}

#[test]
fn a_script_is_kept_as_written_in_a_case_and_in_a_step() {
    let script = json!({
        "decisions": [{ "name": "tasks.seeEffort", "purpose": "field", "deny": { "code": "api.forbidden" } }],
        "scopes": { "channel": { "deny": { "code": "api.not_found" } } },
        "answers": {
            "tasks.getTask": { "status": 200, "body": { "taskId": "t1" } },
            "tasks.health": { "throws": "down" },
            "tasks.getChannel": { "status": 404, "code": "api.not_found", "params": {} },
        },
        "holds": ["tasks.getTask"],
        "hookFailures": { "resolve-scope:channel": "down", "input-rule:endAfterStart": "down" },
    });
    let written: JsonValue = serde_json::from_str(&script.to_string()).unwrap();
    let case = read(&case_with(&json!({
        "script": script,
        "steps": [
            { "script": script },
            { "request": { "method": "GET", "path": "{{nextPage}}" }, "background": true, "expect": { "status": 200 } },
        ],
    })))
    .unwrap();
    let CaseBody::Http(http) = &case.body else {
        panic!("not an http case")
    };
    let [CaseStep::Script(load), CaseStep::Request(step)] = http.steps.as_slice() else {
        panic!("not a script load then a request")
    };

    assert_eq!(http.script.to_json(), written);
    assert_eq!(load.script.to_json(), written);
    assert!(matches!(step.timing, StepTiming::Background));
    assert_eq!(http.hook_calls, None);
}

#[test]
fn a_boot_case_reads_a_refusal_with_its_diagnostic_and_a_start() {
    let refusal =
        json!({ "variant": "missing-decider", "outcome": "refuses", "diagnostic": ["no decider"] });
    let start = json!({ "variant": "allow-listed-framework-route", "outcome": "starts" });
    let body_of = |boot: &Value| read(&boot_case(boot, &json!({}))).unwrap().body;

    assert!(matches!(
        body_of(&refusal),
        CaseBody::Boot(BootExpectation::Refuses { variant: BootVariant::MissingDecider, diagnostic })
            if diagnostic == ["no decider"]
    ));
    assert!(matches!(
        body_of(&start),
        CaseBody::Boot(BootExpectation::Starts {
            variant: BootVariant::AllowListedFrameworkRoute
        })
    ));
}

#[test]
fn a_malformed_boot_case_is_refused_by_its_pointer() {
    let starts = json!({ "variant": "missing-decider", "outcome": "starts" });
    let none = json!({});
    let cases = [
        (
            boot_case(
                &json!({ "variant": "missing-decider", "outcome": "refuses" }),
                &none,
            ),
            "at '/boot/diagnostic'",
        ),
        (
            boot_case(
                &json!({ "variant": "missing-decider", "outcome": "refuses", "diagnostic": [] }),
                &none,
            ),
            "at '/boot/diagnostic'",
        ),
        (
            boot_case(
                &json!({ "variant": "missing-decider", "outcome": "starts", "diagnostic": ["x"] }),
                &none,
            ),
            "at '/boot/diagnostic'",
        ),
        (
            boot_case(
                &json!({ "variant": "missing-cache", "outcome": "starts" }),
                &none,
            ),
            "at '/boot/variant': not a boot variant",
        ),
        (
            boot_case(
                &json!({ "variant": "missing-decider", "outcome": "hangs" }),
                &none,
            ),
            "at '/boot/outcome'",
        ),
        (
            boot_case(&starts, &json!({ "profiles": ["boot", "default"] })),
            "at '/profiles'",
        ),
        (
            boot_case(&starts, &json!({ "steps": [] })),
            "at '/steps': a boot case holds `boot` in place of `steps`",
        ),
        (
            boot_case(&starts, &json!({ "apis": ["tasks"] })),
            "at '/apis'",
        ),
        (
            case_with(&json!({ "boot": starts })),
            "at '/boot': a case with `boot` runs in the `boot` profile only",
        ),
    ];

    for (case, expected) in cases {
        assert_refused(&case, expected);
    }
}

#[test]
fn a_malformed_case_or_step_is_refused_by_its_pointer() {
    let cases = [
        (
            case_with(&json!({ "extra": 1 })),
            "at '/extra': unknown member",
        ),
        (
            case_with(&json!({ "steps": [] })),
            "at '/steps': a case has at least one step",
        ),
        (
            case_with_step_member("background", &json!(false)),
            "at '/steps/0/background'",
        ),
        (
            case_with_step_member("extra", &json!(1)),
            "at '/steps/0/extra': unknown member",
        ),
        (
            {
                let mut case = case_with_step_member("background", &json!(true));
                case["steps"][0]["capture"] = json!({ "a": { "bodyText": true } });
                case
            },
            "at '/steps/0/capture': a background step captures nothing",
        ),
        (
            case_with(&json!({ "steps": [{ "script": {}, "title": "s", "expect": {} }] })),
            "at '/steps/0/expect': unknown member",
        ),
        (
            case_with(&json!({ "hookCalls": [{ "hook": "h" }] })),
            "at '/hookCalls/0/operation'",
        ),
        (
            case_with(
                &json!({ "hookCalls": [{ "hook": "h", "operation": "o", "bucket": { "id": "b", "values": [], "limit": 1.5 } }] }),
            ),
            "at '/hookCalls/0/bucket/limit': the value is an integer",
        ),
    ];

    for (case, expected) in cases {
        assert_refused(&case, expected);
    }
}

#[test]
fn a_malformed_request_is_refused_by_its_pointer() {
    let sign = json!({ "scheme": "stripe-v1", "header": "stripe-signature", "secret": "s", "ageSeconds": -1 });
    let cases = [
        (
            json!({ "path": "v1" }),
            "/path': a path starts with '/' or is one placeholder",
        ),
        (json!({ "method": "get" }), "/method': 'get' does not match"),
        (
            json!({ "headers": { "Accept": "x" } }),
            "/headers/Accept': header names are lowercase",
        ),
        (
            json!({ "body": {}, "bodyText": "{" }),
            "': a request sends either `body` or `bodyText`",
        ),
        (
            json!({ "compress": "gzip" }),
            "/compress': `compress` needs a `body` or `bodyText`",
        ),
        (
            json!({ "bodyText": "{}", "compress": "zstd" }),
            "/compress': the coding is one of gzip",
        ),
        (
            json!({ "bodyText": "{}", "cutCompressedBytes": 8 }),
            "/cutCompressedBytes': `cutCompressedBytes` needs `compress`",
        ),
        (
            json!({ "bodyText": "{}", "compressedMembers": 2 }),
            "/compressedMembers': `compressedMembers` needs `compress`",
        ),
        (
            json!({ "bodyText": "{}", "trailingText": "x" }),
            "/trailingText': `trailingText` needs `compress`",
        ),
        (
            json!({ "bodyText": "{}", "compress": "gzip", "cutCompressedBytes": 0 }),
            "/cutCompressedBytes': `cutCompressedBytes` is",
        ),
        (
            json!({ "bodyText": "{}", "compress": "gzip", "compressedMembers": 1 }),
            "/compressedMembers': `compressedMembers` is",
        ),
        (
            json!({ "sign": sign }),
            "/sign/ageSeconds': `ageSeconds` is",
        ),
        (json!({ "query": [] }), "/query': expected a JSON object"),
    ];

    for (request, expected) in cases {
        let case = case_with_step(&request, &json!({}));

        assert_refused(&case, &format!("at '/steps/0/request{expected}"));
    }
}

#[test]
fn a_malformed_expectation_is_refused_by_its_pointer() {
    let cases = [
        (json!({ "status": 42 }), "/status': the status"),
        (
            json!({ "body": {}, "bodyText": "x" }),
            "': an expectation checks either",
        ),
        (
            json!({ "headers": { "Link": { "absent": true } } }),
            "/headers/Link': header names are lowercase",
        ),
        (
            json!({ "headers": { "link": { "absent": true, "equals": "x" } } }),
            "/headers/link': a header expectation holds one of",
        ),
        (
            json!({ "headers": { "link": {} } }),
            "/headers/link': a header expectation holds one of",
        ),
        (
            json!({ "headers": { "link": { "matches": "x" } } }),
            "/headers/link/matches': unknown member",
        ),
        (
            json!({ "headers": { "link": { "absent": false } } }),
            "/headers/link/absent': `absent` is `true`",
        ),
        (
            json!({ "headers": { "link": { "contains": [] } } }),
            "/headers/link/contains': `contains` lists",
        ),
        (
            json!({ "headers": { "link": { "pattern": "x" } } }),
            "/headers/link/pattern': a server case takes no `pattern`",
        ),
        (json!({ "absent": [] }), "/absent': `absent` lists"),
        (
            json!({ "absent": ["nextCursor"] }),
            "/absent/0': a JSON pointer",
        ),
        (
            json!({ "logLines": {} }),
            "/logLines': a log lines expectation holds",
        ),
        (
            json!({ "logLines": { "contains": [] } }),
            "/logLines/contains': the list holds",
        ),
        (
            json!({ "logLines": { "excludes": [""] } }),
            "/logLines/excludes/0': a text is not empty",
        ),
    ];

    for (expect, expected) in cases {
        let case = case_with_step(&json!({}), &expect);

        assert_refused(&case, &format!("at '/steps/0/expect{expected}"));
    }
}

#[test]
fn a_malformed_capture_is_refused_by_its_pointer() {
    let cases = [
        (
            json!({ "userToken": { "body": "/token" } }),
            "/userToken': a capture cannot take the name",
        ),
        (
            json!({ "a": { "bodyText": false } }),
            "/a/bodyText': `bodyText` is `true`",
        ),
        (
            json!({ "a": { "body": "/x", "header": "link" } }),
            "/a/header': unknown member",
        ),
        (
            json!({ "a": { "header": "link", "pattern": "cursor=.+" } }),
            "/a/pattern': the pattern holds a capturing group",
        ),
        (
            json!({ "a": { "header": "link", "pattern": "(" } }),
            "/a/pattern': not a regular expression",
        ),
        (
            json!({ "a": { "header": "Link", "pattern": "(x)" } }),
            "/a/header': 'Link' does not match",
        ),
    ];

    for (capture, expected) in cases {
        let case = case_with_step_member("capture", &capture);

        assert_refused(&case, &format!("at '/steps/0/capture{expected}"));
    }
}

#[test]
fn a_malformed_script_is_refused_by_its_pointer() {
    let cases = [
        (json!({ "hooks": {} }), "/hooks': unknown member"),
        (
            json!({ "decisions": [{ "name": "roles", "purpose": "query", "deny": { "code": "c" } }] }),
            "/decisions/0/purpose': the purpose",
        ),
        (
            json!({ "scopes": { "channel": { "deny": {} } } }),
            "/scopes/channel/deny/code'",
        ),
        (
            json!({ "answers": { "getTask": { "status": 200 } } }),
            "/answers/getTask': 'getTask' does not match",
        ),
        (
            json!({ "answers": { "tasks.health": { "throws": "down", "status": 500 } } }),
            "/answers/tasks.health/status': unknown member",
        ),
        (
            json!({ "answers": { "tasks.health": { "status": "200" } } }),
            "/answers/tasks.health/status'",
        ),
        (json!({ "holds": ["getTask"] }), "/holds/0'"),
        (
            json!({ "hookFailures": { "relay:tasks": "down" } }),
            "/hookFailures/relay:tasks'",
        ),
        (
            json!({ "hookFailures": { "authenticate:user": true } }),
            "/hookFailures/authenticate:user'",
        ),
    ];

    for (script, expected) in cases {
        assert_refused(
            &case_with_script(&script),
            &format!("at '/script{expected}"),
        );
    }
}

#[test]
fn every_shipped_case_reads() {
    let directory =
        Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages/tools/http-suite/cases");
    let files = read_case_files(&directory, &BODY_MEMBERS).unwrap();

    assert_ne!(files.len(), 0);

    for file in files {
        let read = ServerCase::read(&file.value, file.path.as_str());

        assert!(read.is_ok(), "{}", read.unwrap_err());
    }
}
