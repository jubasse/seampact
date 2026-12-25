//! The reply of a handler's result.

use seampact_runtime::{
    AbsentMember, EmptyResponse, Failure, Headers, JsonResponse, MemberName, Reply, SlotPath,
    Template, TemplateMember,
};
use serde_json::json;

fn headers(reply: &Reply) -> Vec<(&str, &[u8])> {
    reply.headers().iter().collect()
}

#[test]
fn a_bare_payload_is_the_whole_body() -> Result<(), Failure> {
    let answered = Headers::from_iter([("Location", "/v1/tasks/7")]);
    let reply =
        JsonResponse::new(201, "application/json").reply(answered, "/v1/tasks", &["a", "b"])?;

    assert_eq!(
        (reply.status(), reply.body()),
        (201, br#"["a","b"]"#.as_slice())
    );
    assert_eq!(
        headers(&reply),
        [
            ("content-type", b"application/json".as_slice()),
            ("location", b"/v1/tasks/7".as_slice()),
        ]
    );

    Ok(())
}

#[test]
fn an_envelope_holds_the_payload_even_a_null_one() -> Result<(), Failure> {
    const ENVELOPE: Template = Template::Object {
        members: &[
            TemplateMember::new(
                MemberName::Fixed("data"),
                Template::Slot(SlotPath::new("payload", &[])),
            ),
            TemplateMember::new(
                MemberName::Fixed("self"),
                Template::Slot(SlotPath::new("path", &[])),
            ),
            TemplateMember::new(
                MemberName::Fixed("status"),
                Template::Slot(SlotPath::new("status", &[])),
            ),
        ],
        merge: None,
    };
    let response =
        JsonResponse::new(200, "application/json").enveloped(ENVELOPE, AbsentMember::Omitted);

    for payload in [json!({ "id": 7 }), json!(null)] {
        let reply = response.reply(Headers::new(), "/v1/tasks/7", &payload)?;

        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(reply.body()).ok(),
            Some(json!({ "data": payload, "self": "/v1/tasks/7", "status": 200 }))
        );
    }

    Ok(())
}

#[test]
fn a_success_without_a_body_has_no_media_type() -> Result<(), Failure> {
    let reply = EmptyResponse::new(204).reply(Headers::new())?;

    assert_eq!((reply.status(), reply.body()), (204, b"".as_slice()));
    assert_eq!(headers(&reply), []);

    Ok(())
}

#[test]
fn a_header_that_would_split_the_reply_is_unexpected() {
    let split = || Headers::from_iter([("location", "/x\r\nset-cookie: a=b")]);

    assert!(EmptyResponse::new(204).reply(split()).is_err());
    assert!(
        JsonResponse::new(200, "application/json")
            .reply(split(), "/x", &1)
            .is_err()
    );
}
