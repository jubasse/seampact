//! The raw request read by its contract: path, query, headers, then the body.

use std::io::{self, Write};

use flate2::Compression;
use flate2::write::GzEncoder;
use proptest::collection::vec;
use proptest::prelude::*;
use seampact_runtime::{
    BodyContract, DecodedRequest, Headers, Issue, ParameterRule, PathSegment, PathTemplate,
    RawBody, RequestContract, RequestPart, RequestRefusal, ScalarDecoding, WireDecoding,
};
use serde_json::{Value, json};

const LIMIT_BYTES: usize = 64;

const JSON_BODY: BodyContract =
    BodyContract::new("application/json", LIMIT_BYTES, RawBody::Dropped);

const UPDATE_TASK: RequestContract = RequestContract::new(PathTemplate::new(&[
    PathSegment::Literal("tasks"),
    PathSegment::Parameter(ParameterRule::new(
        "taskId",
        WireDecoding::One(ScalarDecoding::Text),
    )),
]))
.with_query(&[ParameterRule::new(
    "dryRun",
    WireDecoding::One(ScalarDecoding::Boolean),
)])
.with_headers(&[
    ParameterRule::new("x-attempt", WireDecoding::One(ScalarDecoding::Number)),
    ParameterRule::new("x-tags", WireDecoding::CommaList(ScalarDecoding::Text)),
])
.with_body(JSON_BODY);

const SIGNED_TASK: RequestContract = UPDATE_TASK.with_body(BodyContract::new(
    "application/json",
    LIMIT_BYTES,
    RawBody::Kept,
));

const TOO_LARGE: RequestRefusal = RequestRefusal::PayloadTooLarge {
    limit_bytes: LIMIT_BYTES,
};

fn malformed_body() -> RequestRefusal {
    RequestRefusal::Malformed(Issue::new(RequestPart::Body, "", "type"))
}

/// The refusal the headers alone decide, if any.
fn refusal_before_reading(fields: &[(&str, &str)]) -> Option<RequestRefusal> {
    UPDATE_TASK
        .open("/tasks/1", "", &fields.iter().copied().collect())
        .err()
}

fn send(
    contract: &RequestContract,
    fields: &[(&str, &str)],
    body: &[u8],
) -> Result<DecodedRequest, RequestRefusal> {
    contract
        .open("/tasks/1", "", &fields.iter().copied().collect())?
        .decode_body(body)
}

fn gzipped(body: &[u8]) -> io::Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(body)?;

    encoder.finish()
}

#[test]
fn a_request_decodes_by_its_contract() {
    let headers = Headers::from_iter([
        ("Content-Type", "application/json; charset=UTF-8"),
        ("Content-Length", "14"),
        ("X-Attempt", "2"),
        ("X-Tags", "a,b"),
        ("X-Undeclared", "secret"),
    ]);
    let head = UPDATE_TASK
        .open("/tasks/a%20b", "dryRun=true&extra=1", &headers)
        .unwrap();
    assert_eq!(head.body_limit_bytes(), Some(LIMIT_BYTES));

    let request = head.decode_body(br#"{"title":null}"#).unwrap();

    assert_eq!(
        Value::Object(request.path().clone()),
        json!({"taskId": "a b"})
    );
    assert_eq!(
        Value::Object(request.query().clone()),
        json!({"dryRun": true, "extra": "1"})
    );
    assert_eq!(
        Value::Object(request.headers().clone()),
        json!({"x-attempt": 2, "x-tags": ["a", "b"]})
    );
    assert_eq!(request.body(), Some(&json!({"title": null})));
    assert_eq!(request.raw_body(), None);
}

#[test]
fn the_path_is_refused_before_the_body() {
    let headers = Headers::from_iter([("content-length", "1000")]);

    assert_eq!(
        UPDATE_TASK.open("/tasks/", "", &headers).unwrap_err(),
        RequestRefusal::UnknownRoute
    );
    assert_eq!(
        UPDATE_TASK.open("/tasks/%FF", "", &headers).unwrap_err(),
        RequestRefusal::Malformed(Issue::new(RequestPart::Path, "/taskId", "type"))
    );
}

#[test]
fn an_announced_body_is_refused_on_its_headers() {
    let json = ("content-type", "application/json");
    let length = ("content-length", "2");
    let unsupported = Some(RequestRefusal::UnsupportedMediaType);

    let cases = [
        (vec![json, length], None),
        (
            vec![("content-type", " Application/JSON ;x=y"), length],
            None,
        ),
        (
            vec![
                ("content-type", "application/json;charset=\"utf8\""),
                length,
            ],
            None,
        ),
        (vec![json, ("content-length", "64")], None),
        (vec![json, ("content-length", "65")], Some(TOO_LARGE)),
        (
            vec![json, ("content-length", "99999999999999999999999")],
            Some(TOO_LARGE),
        ),
        (vec![json, length, ("content-encoding", "GZIP")], None),
        (
            vec![json, length, ("content-encoding", "br")],
            unsupported.clone(),
        ),
        (
            vec![
                json,
                length,
                ("content-encoding", "gzip"),
                ("content-encoding", "gzip"),
            ],
            unsupported.clone(),
        ),
        (vec![length], unsupported.clone()),
        (vec![("transfer-encoding", "chunked")], unsupported.clone()),
        (
            vec![("content-type", "application/merge-patch+json"), length],
            unsupported.clone(),
        ),
        (vec![json, json, length], unsupported.clone()),
        (
            vec![("content-type", "application/json; charset=latin1"), length],
            unsupported.clone(),
        ),
        // The media type comes first, so an oversized body of another type is a 415.
        (
            vec![("content-type", "text/plain"), ("content-length", "65")],
            unsupported,
        ),
        // No body is announced.
        (vec![], None),
        (vec![("content-length", "0")], None),
    ];

    for (fields, expected) in cases {
        assert_eq!(refusal_before_reading(&fields), expected, "{fields:?}");
    }
}

#[test]
fn a_body_no_header_announced_is_checked_once_read() {
    assert_eq!(
        send(&UPDATE_TASK, &[], b"{}"),
        Err(RequestRefusal::UnsupportedMediaType)
    );

    let request = send(&UPDATE_TASK, &[("content-type", "application/json")], b"{}");

    assert_eq!(request.unwrap().body(), Some(&json!({})));
}

#[test]
fn no_byte_is_no_body_and_null_is_one() {
    let json = [("content-type", "application/json")];
    let gzip = [json[0], ("content-encoding", "gzip")];

    assert_eq!(send(&UPDATE_TASK, &[], b"").unwrap().body(), None);
    assert_eq!(
        send(&UPDATE_TASK, &gzip, &gzipped(b"").unwrap())
            .unwrap()
            .body(),
        None
    );
    assert_eq!(
        send(&UPDATE_TASK, &json, b"null").unwrap().body(),
        Some(&Value::Null)
    );
}

#[test]
fn the_bytes_read_are_bounded_and_parsed() {
    let json = [("content-type", "application/json")];
    let gzip = [json[0], ("content-encoding", "gzip")];
    let long_text = format!("\"{}\"", "a".repeat(LIMIT_BYTES));

    assert_eq!(
        send(&UPDATE_TASK, &json, long_text.as_bytes()),
        Err(TOO_LARGE)
    );
    assert_eq!(
        send(&UPDATE_TASK, &gzip, &gzipped(long_text.as_bytes()).unwrap()),
        Err(TOO_LARGE)
    );
    assert_eq!(send(&UPDATE_TASK, &gzip, b"{}"), Err(malformed_body()));
    assert_eq!(
        send(&UPDATE_TASK, &json, br#"{"a":1,"a":2}"#),
        Err(malformed_body())
    );
}

#[test]
fn a_signed_operation_keeps_the_decompressed_bytes() {
    let gzip = [
        ("content-type", "application/json"),
        ("content-encoding", "gzip"),
    ];
    let request = send(&SIGNED_TASK, &gzip, &gzipped(b"{ \"a\": 1 }").unwrap()).unwrap();

    assert_eq!(request.raw_body(), Some(b"{ \"a\": 1 }".as_slice()));
}

#[test]
fn an_operation_without_a_body_never_reads_one() {
    const LIST_TASKS: RequestContract =
        RequestContract::new(PathTemplate::new(&[PathSegment::Literal("tasks")]));

    let headers = Headers::from_iter([("content-length", "1000")]);
    let head = LIST_TASKS.open("/tasks", "", &headers).unwrap();

    assert_eq!(head.body_limit_bytes(), None);
    assert_eq!(head.decode_body(b"not read").unwrap().body(), None);
}

#[test]
fn the_served_limit_is_the_default_when_none_was_sent_and_the_clamp_above_it() {
    const LIST_TASKS: RequestContract =
        RequestContract::new(PathTemplate::new(&[PathSegment::Literal("tasks")])).with_query(&[
            ParameterRule::new("limit", WireDecoding::One(ScalarDecoding::Number)),
        ]);

    let cases: [(&str, Option<i64>, Option<i64>, Value); 14] = [
        ("", Some(30), Some(100), json!({ "limit": 30 })),
        ("limit=99", Some(30), Some(100), json!({ "limit": 99 })),
        ("limit=100", Some(30), Some(100), json!({ "limit": 100 })),
        ("limit=101", Some(30), Some(100), json!({ "limit": 100 })),
        ("limit=1e3", Some(30), Some(100), json!({ "limit": 100 })),
        (
            "limit=9007199254740991",
            Some(30),
            Some(100),
            json!({ "limit": 100 }),
        ),
        // Past 2^53 - 1 the value stays, and the validation answers `maximum`, as Node does.
        (
            "limit=9007199254740992",
            Some(30),
            Some(100),
            json!({ "limit": 9_007_199_254_740_992_i64 }),
        ),
        (
            "limit=9223372036854775807",
            Some(30),
            Some(100),
            json!({ "limit": i64::MAX }),
        ),
        ("", None, Some(100), json!({})),
        ("limit=101", Some(30), None, json!({ "limit": 101 })),
        (
            "limit=many",
            Some(30),
            Some(100),
            json!({ "limit": "many" }),
        ),
        (
            "limit=100.5",
            Some(30),
            Some(100),
            json!({ "limit": 100.5 }),
        ),
        (
            "limit=500&limit=2",
            Some(30),
            Some(100),
            json!({ "limit": [500, 2] }),
        ),
        (
            "other=1",
            Some(30),
            Some(100),
            json!({ "limit": 30, "other": "1" }),
        ),
    ];

    for (raw_query, default_limit, clamped_limit, expected) in cases {
        let head = LIST_TASKS.open("/tasks", raw_query, &Headers::default());
        let mut request = head.unwrap().decode_body(b"").unwrap();

        request.serve_limit("limit", default_limit, clamped_limit);

        assert_eq!(
            Value::Object(request.query().clone()),
            expected,
            "query {raw_query:?}"
        );
    }
}

#[test]
fn debug_shows_no_value() {
    let headers = Headers::from_iter([("content-type", "application/json"), ("x-tags", "secret")]);
    let head = SIGNED_TASK
        .open("/tasks/secret", "extra=secret", &headers)
        .unwrap();
    assert!(!format!("{head:?}").contains("secret"));

    let request = head.decode_body(b"\"secret\"").unwrap();
    assert!(!format!("{request:?}").contains("secret"));
}

proptest! {
    #[test]
    fn any_request_is_decoded_or_refused(
        raw_path in "/tasks/([a-z/%]|%[0-9A-F]{2}|\\PC){0,8}",
        raw_query in "([a-z&=+,%]|%[0-9A-F]{2}|\\PC){0,16}",
        header in vec(any::<u8>(), 0..16),
        coding in prop_oneof![Just("identity"), Just("gzip"), Just("deflate")],
        body in vec(any::<u8>(), 0..80),
    ) {
        let headers = Headers::from_iter([
            ("content-type", b"application/json".to_vec()),
            ("content-encoding", coding.as_bytes().to_vec()),
            ("x-tags", header.clone()),
            ("x-attempt", header.clone()),
            ("content-length", header),
        ]);

        if let Ok(head) = UPDATE_TASK.open(&raw_path, &raw_query, &headers) {
            let refusal = head.decode_body(&body).err();

            prop_assert!(!matches!(refusal, Some(RequestRefusal::UnknownRoute)));
        }
    }
}
