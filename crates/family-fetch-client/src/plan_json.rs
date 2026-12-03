//! An operation's plan as the JSON the client module writes: the members of the runtime's
//! `OperationPlan`, in the order the TypeScript's plan object holds them.

use seampact_json::{JsonNumber, JsonValue};
use seampact_plan::client::{
    ErrorPlan, FactSource, OperationPlan, PageFact, QueryParamPlan, RequestHeaderPlan, SuccessPlan,
};

/// The JSON value of `plan`.
pub(crate) fn operation_plan_json(plan: &OperationPlan) -> JsonValue {
    let mut members: Vec<(&str, JsonValue)> = vec![
        ("method", JsonValue::text(plan.method.as_str())),
        ("path", JsonValue::text(&plan.path)),
        ("query", array_of(&plan.query, query_json)),
        ("headers", array_of(&plan.headers, header_json)),
        ("hasJsonBody", JsonValue::Bool(plan.has_json_body)),
    ];

    if let Some(idempotency) = &plan.idempotency {
        members.push((
            "idempotency",
            JsonValue::object([
                ("header", JsonValue::text(&idempotency.header)),
                ("replayHeader", JsonValue::text(&idempotency.replay_header)),
            ]),
        ));
    }

    if let Some(budget_ms) = plan.budget_ms {
        members.push(("budgetMs", number(budget_ms)));
    }

    if let Some(deadline_header) = &plan.deadline_header {
        members.push(("deadlineHeader", JsonValue::text(deadline_header)));
    }

    members.push(("successes", array_of(&plan.successes, success_json)));
    members.push(("notModified", JsonValue::Bool(plan.not_modified)));
    members.push(("errors", array_of(&plan.errors, error_json)));

    JsonValue::object(members)
}

fn array_of<Item>(items: &[Item], json_of: fn(&Item) -> JsonValue) -> JsonValue {
    JsonValue::Array(items.iter().map(json_of).collect())
}

fn number(value: i64) -> JsonValue {
    JsonValue::Number(JsonNumber::from_i64(value))
}

/// A JSON array of the texts in `items`.
#[must_use]
pub fn texts(items: &[String]) -> JsonValue {
    JsonValue::Array(items.iter().map(|item| JsonValue::text(item)).collect())
}

fn query_json(param: &QueryParamPlan) -> JsonValue {
    JsonValue::object([
        ("name", JsonValue::text(&param.name)),
        ("wire", JsonValue::text(param.wire.as_str())),
    ])
}

fn header_json(header: &RequestHeaderPlan) -> JsonValue {
    JsonValue::Array(vec![
        JsonValue::text(&header.key),
        JsonValue::text(&header.wire_name),
    ])
}

fn success_json(success: &SuccessPlan) -> JsonValue {
    match success {
        SuccessPlan::Empty { status } => JsonValue::object([
            ("status", number(*status)),
            ("shape", JsonValue::text("empty")),
        ]),
        SuccessPlan::Payload {
            status,
            shape,
            payload,
        } => JsonValue::object([
            ("status", number(*status)),
            ("shape", JsonValue::text(shape.as_str())),
            ("payload", texts(payload)),
        ]),
        SuccessPlan::Page {
            status,
            items,
            facts,
        } => JsonValue::object([
            ("status", number(*status)),
            ("shape", JsonValue::text("page")),
            ("items", texts(items)),
            ("facts", array_of(facts, fact_json)),
        ]),
    }
}

fn fact_json(fact: &PageFact) -> JsonValue {
    JsonValue::object([
        ("role", JsonValue::text(&fact.role)),
        ("value", JsonValue::text(fact.value.as_str())),
        ("required", JsonValue::Bool(fact.required)),
        ("source", source_json(&fact.source)),
    ])
}

/// The JSON value of where a page fact is read from, as the runtime plan holds it.
#[must_use]
pub fn source_json(source: &FactSource) -> JsonValue {
    match source {
        FactSource::Body { path } => {
            JsonValue::object([("from", JsonValue::text("body")), ("path", texts(path))])
        }
        FactSource::Header { header } => JsonValue::object([
            ("from", JsonValue::text("header")),
            ("header", JsonValue::text(header)),
        ]),
        FactSource::Link { rel } => JsonValue::object([
            ("from", JsonValue::text("link")),
            ("rel", JsonValue::text(rel)),
        ]),
        FactSource::LinkParam { rel, param } => JsonValue::object([
            ("from", JsonValue::text("linkParam")),
            ("rel", JsonValue::text(rel)),
            ("param", JsonValue::text(param)),
        ]),
    }
}

fn error_json(error: &ErrorPlan) -> JsonValue {
    let mut members: Vec<(&str, JsonValue)> = vec![
        ("code", JsonValue::text(error.code.as_str())),
        ("status", number(error.status)),
    ];

    if let Some(params) = &error.params {
        members.push(("params", texts(params)));
    }

    JsonValue::object(members)
}
