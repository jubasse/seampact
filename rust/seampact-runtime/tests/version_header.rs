//! The version of a write in a request header: the 428 and the 412 the boundary answers before the handler.

use seampact_runtime::{
    AbsentMember, ApiContract, ErrorContract, ErrorFormat, Failure, Headers, ObjectTemplate,
    OperationContract, RefusalContract, RefusalRole, Template,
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
