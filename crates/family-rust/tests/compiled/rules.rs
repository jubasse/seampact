//! Compiled by `schemas_module.rs` beside the generated module: the rules of an app, written by hand and with the
//! `validator` crate. The issues are those the Node servers answer for the same refusals.

use std::error::Error;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use generated_schemas::operations::{
    ArrangeShelfHeaders, ArrangeShelfInput, ArrangeShelfPath, UpdateTaskInput,
};
use generated_schemas::rules::{ARRANGE_SHELF_NAMES, InputRuleResult, NoRules, TasksInputRules};
use generated_schemas::schemas::{Shelf, ShelfOwner};
use seampact_runtime::{
    AbsentMember, ApiContract, ErrorContract, ErrorFormat, MemberName, ObjectTemplate,
    OperationContract, RefusalContract, RefusalRole, RequestPart, SlotPath, Template,
    TemplateMember, Violation, violations_from,
};
use serde_json::{Value, json};
use validator::{Validate, ValidationError};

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
static OPERATION: OperationContract =
    OperationContract::new(&API, "arrangeShelf", &FORMAT, REFUSALS);

/// The answer of a rule that waits for nothing.
fn answer(rule: impl Future<Output = InputRuleResult> + Send) -> InputRuleResult {
    match pin!(rule).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(answer) => answer,
        Poll::Pending => Err("the rule waits".into()),
    }
}

/// The issues of the 400 that `violations` give.
fn issues(violations: Vec<Violation>) -> Result<Value, Box<dyn Error>> {
    let failure = OPERATION
        .check_violations(violations)
        .err()
        .ok_or("the input is accepted")?;
    let reply = OPERATION.failure_reply(failure).reply;
    let body: Value = serde_json::from_slice(reply.body())?;

    assert_eq!(reply.status(), 400);

    Ok(body["issues"].clone())
}

fn shelf(name: &str, owner: &str, sub_shelves: Vec<Shelf>) -> Shelf {
    let owner = ShelfOwner {
        display_name: owner.to_owned(),
    };

    Shelf {
        shelf_name: name.to_owned(),
        a_b_c: None,
        owner,
        sub_shelves,
        owner_rows: None,
        last_notice: None,
    }
}

fn input(body: Shelf) -> ArrangeShelfInput {
    ArrangeShelfInput {
        path: ArrangeShelfPath {
            channel_id: "closed".to_owned(),
            task_id: "t".to_owned(),
        },
        headers: ArrangeShelfHeaders {
            idempotency_key: "k".to_owned(),
        },
        body,
    }
}

/// An app that writes a rule on one operation, by hand.
struct HandWritten;

impl TasksInputRules for HandWritten {
    async fn arrange_shelf(&self, input: &ArrangeShelfInput) -> InputRuleResult {
        let mut violations = Vec::new();

        if input.body.shelf_name == "unreadable" {
            return Err("the catalogue does not answer".into());
        }

        if input.path.channel_id == "closed" {
            violations.push(Violation::new(
                RequestPart::Path,
                "/channelId",
                "openChannel",
            ));
        }

        if input.body.sub_shelves.is_empty() {
            violations.push(Violation::new(RequestPart::Body, "subShelves", "notEmpty"));
            violations.push(Violation::new(
                RequestPart::Body,
                "/subShelves",
                "not a name",
            ));
        }

        Ok(violations)
    }
}

#[test]
fn a_rule_written_by_hand_refuses_two_parts() -> Result<(), Box<dyn Error>> {
    let refused = answer(HandWritten.arrange_shelf(&input(shelf("a", "b", Vec::new()))));

    assert_eq!(
        issues(refused.map_err(|error| error.to_string())?)?,
        json!([
            { "in": "path", "pointer": "/channelId", "rule": "app.openChannel" },
            { "in": "body", "pointer": "", "rule": "app.notEmpty" },
            { "in": "body", "pointer": "/subShelves", "rule": "app.invalid" },
        ])
    );

    let failed = answer(HandWritten.arrange_shelf(&input(shelf("unreadable", "b", Vec::new()))));

    assert_eq!(
        failed.map_err(|error| error.to_string()),
        Err("the catalogue does not answer".to_owned())
    );

    Ok(())
}

#[test]
fn an_operation_without_a_rule_accepts_its_input() -> Result<(), Box<dyn Error>> {
    let update: UpdateTaskInput = UpdateTaskInput {
        path: generated_schemas::operations::UpdateTaskPath {
            channel_id: "closed".to_owned(),
            task_id: "t".to_owned(),
        },
        headers: generated_schemas::operations::UpdateTaskHeaders {
            idempotency_key: "k".to_owned(),
        },
        body: serde_json::from_value(json!({ "expectedVersion": 1 }))?,
    };
    let shelf = input(shelf("a", "b", Vec::new()));

    for accepted in [
        answer(HandWritten.update_task(&update)),
        answer(NoRules.update_task(&update)),
        answer(NoRules.arrange_shelf(&shelf)),
    ] {
        assert_eq!(accepted.map_err(|error| error.to_string())?, []);
    }

    Ok(())
}

/// The fields the rules of an app read, under the names of the generated types.
#[derive(Validate)]
#[validate(schema(function = "whole_input", code = "consistent"))]
struct ShelfRules {
    #[validate(nested)]
    path: PathRules,
    #[validate(nested)]
    headers: HeaderRules,
    #[validate(nested)]
    body: BodyRules,
}

#[derive(Validate)]
struct PathRules {
    #[validate(length(min = 10, code = "openChannel"))]
    channel_id: String,
}

#[derive(Validate)]
struct HeaderRules {
    #[validate(length(min = 10, code = "longKey"))]
    idempotency_key: String,
}

#[derive(Validate)]
struct BodyRules {
    #[validate(length(min = 3, code = "longName"))]
    shelf_name: String,
    #[validate(length(min = 1, code = "coded"))]
    a_b_c: Option<String>,
    #[validate(nested)]
    owner: OwnerRules,
    #[validate(nested)]
    sub_shelves: Vec<BodyRules>,
    #[validate(length(min = 1, code = "unknownField"))]
    computed_by_the_app: String,
}

#[derive(Validate)]
struct OwnerRules {
    #[validate(length(min = 3, code = "longName"))]
    display_name: String,
}

fn whole_input(rules: &ShelfRules) -> Result<(), ValidationError> {
    if rules.body.shelf_name == rules.body.owner.display_name {
        return Err(ValidationError::new("consistent"));
    }

    Ok(())
}

impl From<&Shelf> for BodyRules {
    fn from(shelf: &Shelf) -> Self {
        Self {
            shelf_name: shelf.shelf_name.clone(),
            a_b_c: shelf.a_b_c.clone(),
            owner: OwnerRules {
                display_name: shelf.owner.display_name.clone(),
            },
            sub_shelves: shelf.sub_shelves.iter().map(Self::from).collect(),
            computed_by_the_app: String::new(),
        }
    }
}

/// An app that keeps the `validator` crate inside its method.
struct WithValidator;

impl TasksInputRules for WithValidator {
    async fn arrange_shelf(&self, input: &ArrangeShelfInput) -> InputRuleResult {
        let rules = ShelfRules {
            path: PathRules {
                channel_id: input.path.channel_id.clone(),
            },
            headers: HeaderRules {
                idempotency_key: input.headers.idempotency_key.clone(),
            },
            body: BodyRules::from(&input.body),
        };
        let errors = rules.validate().err().unwrap_or_default();

        Ok(violations_from(&errors, &ARRANGE_SHELF_NAMES))
    }
}

#[test]
fn a_rule_of_the_validator_crate_points_at_the_names_on_the_wire() -> Result<(), Box<dyn Error>> {
    let deepest = Shelf {
        a_b_c: Some(String::new()),
        ..shelf("long", "x", Vec::new())
    };
    let middle = shelf(
        "long",
        "long",
        vec![shelf("long", "long", Vec::new()), deepest],
    );
    let refused = answer(WithValidator.arrange_shelf(&input(shelf("a", "a", vec![middle]))));
    let issue = |part: &str, pointer: &str, rule: &str| json!({ "in": part, "pointer": pointer, "rule": rule });

    // The struct validator runs only once every field passes, and a field the table lacks points at its parent.
    assert_eq!(
        issues(refused.map_err(|error| error.to_string())?)?,
        json!([
            issue("path", "/channelId", "app.openChannel"),
            issue("header", "/idempotency-key", "app.longKey"),
            issue("body", "/shelfName", "app.longName"),
            issue("body", "/owner/displayName", "app.longName"),
            issue("body", "/subShelves/0/subShelves/0", "app.unknownField"),
            issue("body", "/subShelves/0/subShelves/1/a~1b~0c", "app.coded"),
            issue(
                "body",
                "/subShelves/0/subShelves/1/owner/displayName",
                "app.longName"
            ),
            issue("body", "/subShelves/0/subShelves/1", "app.unknownField"),
            issue("body", "/subShelves/0", "app.unknownField"),
            issue("body", "", "app.unknownField"),
        ])
    );

    Ok(())
}
