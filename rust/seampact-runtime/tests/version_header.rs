//! The version of a write in a request header: the 428 and the 412 the boundary answers before the handler.

use seampact_runtime::{
    AbsentMember, ApiContract, DecodedRequest, ErrorContract, ErrorFormat, Failure, Headers,
    Method, ObjectTemplate, OperationContract, ParameterRule, PathSegment, PathTemplate,
    RefusalContract, RefusalRole, RequestContract, RequestRefusal, ScalarDecoding, Template,
    WireDecoding, request_fingerprint,
};

static FORMAT: ErrorFormat = ErrorFormat::new(
    "application/json",
    Template::Object(ObjectTemplate::new(&[])),
    AbsentMember::Omitted,
);
static INTERNAL: ErrorContract = ErrorContract::new("api.internal", 500, "failed");
static REQUIRED: ErrorContract = ErrorContract::new("api.versionRequired", 428, "refused");
static STALE: ErrorContract = ErrorContract::new("notes.stale", 412, "conflict");
static API: ApiContract = ApiContract::new("notes", &["/v1"], &FORMAT, &INTERNAL);
static CREATE_NOTE: OperationContract = OperationContract::new(
    &API,
    "createNote",
    &FORMAT,
    &[
        RefusalContract::new(RefusalRole::PreconditionRequired, &REQUIRED),
        RefusalContract::new(RefusalRole::PreconditionFailed, &STALE),
    ],
);
static UPDATE_NOTE: OperationContract = CREATE_NOTE.with_version_header("If-Match");
static UPDATE_MEMO: OperationContract = CREATE_NOTE.with_version_header("X-Version");

/// The version handed over, or the status of the refusal.
fn sent_version(operation: &OperationContract, sent: &[&str]) -> Result<Option<String>, u16> {
    let name = if *operation == UPDATE_MEMO {
        "x-version"
    } else {
        "if-match"
    };
    let headers = sent.iter().map(|value| (name, *value)).collect();
    let status = |failure: Failure| operation.failure_reply(failure).reply.status();

    operation.sent_version(&headers).map_err(status)
}

#[test]
fn the_handler_gets_the_version_of_one_tag_without_its_quotes() {
    for (sent, version) in [
        ("\"7\"", "7"),
        ("W/\"7\"", "7"),
        (" \"7\"\t", "7"),
        ("\"\"", ""),
        ("\"a, b\"", "a, b"),
    ] {
        assert_eq!(
            sent_version(&UPDATE_NOTE, &[sent]),
            Ok(Some(version.to_owned())),
            "{sent}"
        );
    }
}

#[test]
fn a_write_without_a_version_is_a_428() {
    for sent in [&[] as &[&str], &[""], &["  "], &["*"]] {
        assert_eq!(sent_version(&UPDATE_NOTE, sent), Err(428), "{sent:?}");
    }

    assert_eq!(sent_version(&UPDATE_MEMO, &[""]), Err(428));
}

#[test]
fn a_header_that_can_match_no_version_is_a_412() {
    for sent in [
        &["7"] as &[&str],
        &["\"7"],
        &["\""],
        &["w/\"7\""],
        &["\"7\", \"8\""],
        &["\"7\"", "\"8\""],
    ] {
        assert_eq!(sent_version(&UPDATE_NOTE, sent), Err(412), "{sent:?}");
    }
}

static VERSIONED: RequestContract =
    RequestContract::new(PathTemplate::new(&[PathSegment::Literal("notes")])).with_headers(&[
        ParameterRule::new("if-match", WireDecoding::One(ScalarDecoding::Text)),
    ]);

fn request(contract: &RequestContract, tag: &str) -> Result<DecodedRequest, RequestRefusal> {
    contract
        .open("/notes", "", &Headers::from_iter([("If-Match", tag)]))?
        .decode_body(b"")
}

#[test]
fn a_strong_and_a_weak_tag_of_one_version_have_one_fingerprint() {
    let fingerprint = |request: &DecodedRequest| {
        request_fingerprint(Method::Patch, "/notes", request, &["if-match"])
    };
    let unquoted = fingerprint(&request(&VERSIONED, "7").unwrap());

    for tag in ["\"7\"", "W/\"7\""] {
        let mut handed_over = request(&VERSIONED, tag).unwrap();
        UPDATE_NOTE
            .hand_over_version(&mut handed_over, "7")
            .unwrap();

        assert_eq!(handed_over.headers()["if-match"], "7");
        assert_eq!(fingerprint(&handed_over), unquoted, "{tag}");
    }
}

#[test]
fn a_version_header_the_request_does_not_declare_is_the_api_s_500() {
    let contract = RequestContract::new(PathTemplate::new(&[PathSegment::Literal("notes")]));
    let mut undeclared = request(&contract, "\"7\"").unwrap();
    let failure = UPDATE_NOTE
        .hand_over_version(&mut undeclared, "7")
        .unwrap_err();
    let answer = UPDATE_NOTE.failure_reply(failure);

    assert_eq!(answer.reply.status(), 500);
    assert!(
        answer
            .unexpected
            .is_some_and(|cause| cause.to_string().contains("'If-Match'"))
    );
}

#[test]
fn another_header_reaches_the_handler_as_it_is() {
    assert_eq!(sent_version(&UPDATE_MEMO, &["*"]), Ok(None));
    assert_eq!(sent_version(&UPDATE_MEMO, &["7"]), Ok(None));
}

#[test]
fn an_operation_without_a_version_header_reads_none() {
    assert!(matches!(
        CREATE_NOTE.sent_version(&Headers::new()),
        Ok(None)
    ));
    assert_eq!(sent_version(&CREATE_NOTE, &["*"]), Ok(None));
}
