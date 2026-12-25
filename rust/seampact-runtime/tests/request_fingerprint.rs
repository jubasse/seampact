//! The fingerprint of a request, with the digests the Node and Spring Boot servers give the same one.

use seampact_runtime::{
    BodyContract, DecodedRequest, Headers, Method, ParameterRule, PathSegment, PathTemplate,
    RawBody, RequestContract, RequestRefusal, ScalarDecoding, WireDecoding, request_fingerprint,
};

const TEXT: WireDecoding = WireDecoding::One(ScalarDecoding::Text);

const CREATE_TASK: RequestContract = RequestContract {
    path: PathTemplate::new(&[
        PathSegment::Literal("v1"),
        PathSegment::Literal("channels"),
        PathSegment::Parameter(ParameterRule::new("channelId", TEXT)),
        PathSegment::Literal("tasks"),
    ]),
    query: &[],
    headers: &[
        ParameterRule::new("authorization", TEXT),
        ParameterRule::new("idempotency-key", TEXT),
        ParameterRule::new("x-request-source", TEXT),
    ],
    body: Some(BodyContract::new(
        "application/json",
        1024,
        RawBody::Dropped,
    )),
};

/// The values of `idempotency-fingerprint.test.ts` in the Node server runtime.
const NO_HEADER_FINGERPRINT: &str =
    "8077418dab76b54fb536c8931896c2781fd2cbb0bb0e4a53e00f53131af694aa";
const SOURCE_HEADER_FINGERPRINT: &str =
    "55783fe63deeec1c2b65e4f36cd854050ec43f7788e672472aa6f13a2db0ad55";

fn create_task(
    raw_path: &str,
    authorization: &str,
    body: &[u8],
) -> Result<DecodedRequest, RequestRefusal> {
    let headers = Headers::from_iter([
        ("Content-Type", "application/json"),
        ("Authorization", authorization),
        ("Idempotency-Key", "key-1"),
        ("X-Request-Source", "mobile"),
    ]);

    CREATE_TASK.open(raw_path, "", &headers)?.decode_body(body)
}

fn fingerprint(request: &DecodedRequest, counted_headers: &[&str]) -> String {
    request_fingerprint(
        Method::Post,
        "/v1/channels/{channelId}/tasks",
        request,
        counted_headers,
    )
}

#[test]
fn a_request_has_the_fingerprint_of_the_other_servers() {
    let request = create_task(
        "/v1/channels/c1/tasks",
        "Bearer old",
        br#"{"title":"Plan"}"#,
    )
    .unwrap();

    assert_eq!(fingerprint(&request, &[]), NO_HEADER_FINGERPRINT);
    assert_eq!(
        fingerprint(&request, &["x-request-source"]),
        SOURCE_HEADER_FINGERPRINT
    );
}

#[test]
fn the_same_request_written_differently_keeps_its_fingerprint() {
    let retry = create_task(
        "/v1/channels/%631/tasks",
        "Bearer refreshed",
        br#" { "\u0074itle" : "Pl\u0061n" } "#,
    )
    .unwrap();

    assert_eq!(fingerprint(&retry, &[]), NO_HEADER_FINGERPRINT);
}

#[test]
fn another_input_has_another_fingerprint() {
    let path = "/v1/channels/c1/tasks";
    let requests = [
        create_task(
            "/v1/channels/c2/tasks",
            "Bearer old",
            br#"{"title":"Plan"}"#,
        ),
        create_task(path, "Bearer old", br#"{"title":"Plans"}"#),
        create_task(path, "Bearer old", b"null"),
        create_task(path, "Bearer old", b""),
    ];

    let mut fingerprints: Vec<String> = requests
        .into_iter()
        .map(|request| fingerprint(&request.unwrap(), &[]))
        .collect();
    fingerprints.push(NO_HEADER_FINGERPRINT.to_owned());
    fingerprints.sort_unstable();
    fingerprints.dedup();

    assert_eq!(fingerprints.len(), 5);
}
