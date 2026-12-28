//! What an app's input rules refuse, in the reply of the contract.

mod event_log;

use seampact_runtime::{
    AbsentMember, ApiContract, ErrorContract, ErrorFormat, MemberName, ObjectTemplate,
    OperationContract, RefusalContract, RefusalRole, RequestPart, SlotPath, Template,
    TemplateMember, Violation,
};
use serde_json::{Value, json};

use event_log::Log;

const fn slot(name: &'static str) -> TemplateMember {
    TemplateMember::new(
        MemberName::Fixed(name),
        Template::Slot(SlotPath::new(name, &[])),
    )
}

static FORMAT: ErrorFormat = ErrorFormat::new(
    "application/json",
    Template::Object(ObjectTemplate::new(&[slot("code")]).merging("params")),
    AbsentMember::Omitted,
);
static INTERNAL: ErrorContract = ErrorContract::new("api.internal", 500, "failed");
static INVALID: ErrorContract = ErrorContract::new("api.invalid", 400, "refused");
static API: ApiContract = ApiContract::new("tasks", &["/v1"], &FORMAT, &INTERNAL);

static REFUSALS: &[RefusalContract] = &[RefusalContract::new(RefusalRole::SchemaInvalid, &INVALID)
    .with_params(Template::Object(ObjectTemplate::new(&[slot("issues")])))];

const fn operation(id: &'static str) -> OperationContract {
    OperationContract::new(&API, id, &FORMAT, REFUSALS)
}

/// The issues of the 400 the violations give.
fn issues(operation: OperationContract, violations: Vec<Violation>) -> Value {
    let Err(failure) = operation.check_violations(violations) else {
        return Value::Null;
    };
    let answer = operation.failure_reply(failure);
    let body: Value = serde_json::from_slice(answer.reply.body()).unwrap_or_default();

    assert_eq!(answer.reply.status(), 400);
    assert_eq!(body.pointer("/code"), Some(&json!("api.invalid")));

    body.pointer("/issues").cloned().unwrap_or_default()
}

/// The name a rule gets on the wire.
fn rule_on_the_wire(operation_id: &'static str, name: &str) -> Value {
    let violation = Violation::new(RequestPart::Body, "", name.to_owned());

    issues(operation(operation_id), vec![violation])
        .pointer("/0/rule")
        .cloned()
        .unwrap_or_default()
}

#[test]
fn an_input_without_violation_goes_on() {
    assert!(operation("goesOn").check_violations(Vec::new()).is_ok());
}

#[test]
fn a_violation_is_an_issue_named_after_the_app_s_rule() {
    let violations = vec![
        Violation::new(RequestPart::Body, "/end", "endAfterStart"),
        Violation::new(RequestPart::Headers, "/x-source", "known-source"),
    ];

    assert_eq!(
        issues(operation("named"), violations),
        json!([
            { "in": "body", "pointer": "/end", "rule": "app.endAfterStart" },
            { "in": "header", "pointer": "/x-source", "rule": "app.known-source" }
        ])
    );
}

#[test]
fn a_reply_reports_the_first_hundred_violations() {
    let violations = (0..150)
        .map(|index| Violation::new(RequestPart::Body, format!("/{index}"), "unique"))
        .collect();
    let reported = issues(operation("hundred"), violations);

    assert_eq!(reported.as_array().map(Vec::len), Some(100));
    assert_eq!(reported[99]["pointer"], "/99");
}

#[test]
fn a_usable_name_has_the_shape_every_server_reads() {
    let longest = "a".repeat(64);
    let usable = [
        "a",
        "A1_.-",
        "minLength",
        longest.as_str(),
        "facade00-0000-4000-8000-00000000000",
        "facade00-0000-4000-8000-00000000000g",
    ];

    for name in usable {
        assert_eq!(
            rule_on_the_wire("usable", name),
            format!("app.{name}"),
            "{name}"
        );
    }

    let too_long = "a".repeat(65);
    let unusable = [
        "",
        "1st",
        "_private",
        "end after start",
        "après",
        "end\n",
        too_long.as_str(),
        "facade00-0000-4000-8000-000000000000",
        "FACADE00-0000-4000-8000-000000000000",
    ];

    for name in unusable {
        assert_eq!(
            rule_on_the_wire("unusable", name),
            "app.invalid",
            "{name:?}"
        );
    }
}

#[test]
fn a_malformed_pointer_is_logged_once_and_its_issue_goes_out_without_it() {
    let log = Log::default();
    let reported = tracing::subscriber::with_default(log.clone(), || {
        let violations = ["end", "/a~b", "/a~", "/a~2", "/a~1b~0/0/", ""]
            .map(|pointer| Violation::new(RequestPart::Body, pointer, "late"));

        issues(operation("malformed"), violations.to_vec())
    });
    let pointers: Vec<&Value> = reported
        .as_array()
        .into_iter()
        .flatten()
        .map(|issue| &issue["pointer"])
        .collect();

    assert_eq!(pointers, ["", "", "", "", "/a~1b~0/0/", ""]);

    let lines = log.lines();

    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("operation=\"malformed\"") && lines[0].contains("rule=\"late\""),
        "{lines:?}"
    );
}

#[test]
fn an_unusable_name_is_logged_once_per_rule() {
    let log = Log::default();

    tracing::subscriber::with_default(log.clone(), || {
        for name in ["not usable", "not usable", "nor this one", "usable"] {
            rule_on_the_wire("logged", name);
        }

        rule_on_the_wire("loggedToo", "not usable");
    });

    let lines = log.lines();

    assert_eq!(lines.len(), 3, "{lines:?}");

    for (line, (operation_id, name)) in lines.iter().zip([
        ("logged", "not usable"),
        ("logged", "nor this one"),
        ("loggedToo", "not usable"),
    ]) {
        assert!(
            line.contains(&format!("operation={operation_id:?}")),
            "{line}"
        );
        assert!(line.contains(&format!("rule={name:?}")), "{line}");
    }
}
