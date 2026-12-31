//! Step 7 of the check order: a member of the body sent without its right is the 403 of the contract.

use seampact_runtime::{
    AbsentMember, ApiContract, BodyContract, Decision, ErrorContract, ErrorFormat, Failure,
    Headers, MemberName, ObjectTemplate, OperationContract, PathSegment, PathTemplate, RawBody,
    RefusalContract, RefusalRole, RequestContract, RequestRefusal, SlotPath, Template,
    TemplateMember,
};
use serde_json::{Value, json};

const EFFORT: &str = "/effort";

const fn slot(name: &'static str, read_from: &'static str) -> TemplateMember {
    TemplateMember::new(
        MemberName::Fixed(name),
        Template::Slot(SlotPath::new(read_from, &[])),
    )
}

static FORMAT: ErrorFormat = ErrorFormat::new(
    "application/json",
    Template::Object(ObjectTemplate::new(&[slot("code", "code")]).merging("params")),
    AbsentMember::Omitted,
);
static INTERNAL: ErrorContract = ErrorContract::new("api.internal", 500, "failed");
static FORBIDDEN: ErrorContract =
    ErrorContract::new("api.forbidden", 403, "forbidden").with_required_params(&["field"]);
static BANNED: ErrorContract = ErrorContract::new("users.banned", 403, "forbidden");
static API: ApiContract = ApiContract::new("tasks", &["/v1"], &FORMAT, &INTERNAL);
static CREATE_TASK: OperationContract = OperationContract::new(
    &API,
    "createTask",
    &FORMAT,
    &[
        RefusalContract::new(RefusalRole::Forbidden, &FORBIDDEN).with_params(Template::Object(
            ObjectTemplate::new(&[slot("field", "pointer")]),
        )),
    ],
);
static REQUEST: RequestContract =
    RequestContract::new(PathTemplate::new(&[PathSegment::Literal("tasks")])).with_body(
        BodyContract::new("application/json", 1024, RawBody::Dropped),
    );

fn sends_member(body: &Value, pointer: &str) -> Result<bool, RequestRefusal> {
    let headers = Headers::from_iter([("content-type", "application/json")]);

    let request = REQUEST
        .open("/tasks", "", &headers)?
        .decode_body(body.to_string().as_bytes())?;

    Ok(request.sends_member(pointer))
}

/// The status and the body of the refusal; none when the request goes on.
fn refusal(decision: Decision<Failure>) -> Option<(u16, Value)> {
    let failure = CREATE_TASK.check_restricted_field(EFFORT, decision).err()?;
    let reply = CREATE_TASK.failure_reply(failure).reply;
    let body = serde_json::from_slice(reply.body()).ok()?;

    Some((reply.status(), body))
}

#[test]
fn a_member_is_sent_when_the_body_names_it() {
    for (body, pointer, is_sent) in [
        (json!({ "effort": 3 }), EFFORT, true),
        (json!({ "effort": null }), EFFORT, true),
        (json!({ "a/b~c": 1 }), "/a~1b~0c", true),
        (json!({ "title": "effort" }), EFFORT, false),
        (json!([1]), "/0", false),
        (json!([{ "title": "a" }, { "effort": 3 }]), EFFORT, true),
        (json!([[{ "effort": null }]]), EFFORT, true),
        (json!([{ "title": "effort" }, "effort"]), EFFORT, false),
        (json!([]), EFFORT, false),
    ] {
        assert_eq!(sends_member(&body, pointer), Ok(is_sent), "{body}");
    }
}

#[test]
fn a_denied_right_is_a_403_that_names_the_member() {
    assert_eq!(
        refusal(Decision::Deny(Failure::declared(&FORBIDDEN))),
        Some((403, json!({ "code": "api.forbidden", "field": "/effort" })))
    );
    assert_eq!(
        refusal(Decision::Deny(Failure::declared_with(
            &FORBIDDEN,
            &json!({ "field": "mine", "plan": "pro" }),
        ))),
        Some((
            403,
            json!({ "code": "api.forbidden", "field": "/effort", "plan": "pro" })
        ))
    );
}

#[test]
fn a_denial_with_another_code_keeps_its_own_parameters() {
    assert_eq!(
        refusal(Decision::Deny(Failure::declared_with(
            &BANNED,
            &json!({ "until": "May" }),
        ))),
        Some((403, json!({ "code": "users.banned", "until": "May" })))
    );
}

#[test]
fn an_allowed_right_goes_on_and_a_hook_that_cannot_tell_is_a_500() {
    assert_eq!(refusal(Decision::Allow), None);
    assert_eq!(
        refusal(Decision::Internal("the plan is down".into())),
        Some((500, json!({ "code": "api.internal" })))
    );
}
