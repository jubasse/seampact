//! The plan and the error writings as the JSON the mocks module writes: the members of the
//! runtime's `MockPlan` and `ErrorWritings`, in the order the TypeScript's objects hold them.

use indexmap::IndexMap;
use seampact_json::{JsonNumber, JsonObject, JsonValue};
use seampact_plan::client::FactSource;

use crate::error_writings::{ErrorAttachment, ErrorWriting, ErrorWritings};
use crate::mock_plan::{MockExample, MockPlan};
use crate::success_writing::{PageFactWriting, SuccessWriting};

/// The JSON value of `plan`.
pub fn mock_plan_json(plan: &MockPlan) -> JsonValue {
    let mut members: Vec<(&str, JsonValue)> = vec![
        ("operation", JsonValue::text(&plan.operation)),
        ("member", JsonValue::text(&plan.member)),
        ("method", JsonValue::text(&plan.method)),
        ("route", JsonValue::text(&plan.route)),
        ("path", JsonValue::text(&plan.path)),
        ("shadowedBy", texts(&plan.shadowed_by)),
        ("format", JsonValue::text(&plan.format)),
        (
            "successes",
            JsonValue::Array(plan.successes.iter().map(success_json).collect()),
        ),
        ("errors", attachments_json(&plan.errors)),
    ];

    if let Some(example) = &plan.example {
        members.push(("example", example_json(example)));
    }

    JsonValue::object(members)
}

/// The JSON value of `writings`.
pub fn error_writings_json(writings: &ErrorWritings) -> JsonValue {
    let by_format: JsonObject = writings
        .iter()
        .map(|(format_id, codes)| {
            let by_code: JsonObject = codes
                .iter()
                .map(|(code, writing)| (code.clone(), error_writing_json(writing)))
                .collect();

            (format_id.clone(), JsonValue::Object(by_code))
        })
        .collect();

    JsonValue::Object(by_format)
}

fn number(value: i64) -> JsonValue {
    JsonValue::Number(JsonNumber::from_i64(value))
}

fn texts(items: &[String]) -> JsonValue {
    JsonValue::Array(items.iter().map(|item| JsonValue::text(item)).collect())
}

fn success_json(success: &SuccessWriting) -> JsonValue {
    match success {
        SuccessWriting::Empty { status } => JsonValue::object([
            ("status", number(*status)),
            ("shape", JsonValue::text("empty")),
        ]),
        SuccessWriting::Payload {
            status,
            media,
            payload,
        } => JsonValue::object([
            ("status", number(*status)),
            ("shape", JsonValue::text("payload")),
            ("media", JsonValue::text(media)),
            ("payload", texts(payload)),
        ]),
        SuccessWriting::Page {
            status,
            media,
            items,
            facts,
        } => JsonValue::object([
            ("status", number(*status)),
            ("shape", JsonValue::text("page")),
            ("media", JsonValue::text(media)),
            ("items", texts(items)),
            (
                "facts",
                JsonValue::Array(facts.iter().map(fact_json).collect()),
            ),
        ]),
    }
}

fn fact_json(fact: &PageFactWriting) -> JsonValue {
    JsonValue::object([
        ("role", JsonValue::text(&fact.role)),
        ("source", source_json(&fact.source)),
    ])
}

fn source_json(source: &FactSource) -> JsonValue {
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

fn attachments_json(attachments: &IndexMap<String, ErrorAttachment>) -> JsonValue {
    let by_code: JsonObject = attachments
        .iter()
        .map(|(code, attachment)| (code.clone(), attachment_json(attachment)))
        .collect();

    JsonValue::Object(by_code)
}

fn attachment_json(attachment: &ErrorAttachment) -> JsonValue {
    let Some(retry_header) = &attachment.retry_header else {
        return JsonValue::object([]);
    };

    JsonValue::object([(
        "retryHeader",
        JsonValue::object([
            ("name", JsonValue::text(&retry_header.name)),
            ("param", JsonValue::text(&retry_header.param)),
            ("unit", JsonValue::text(&retry_header.unit)),
        ]),
    )])
}

fn example_json(example: &MockExample) -> JsonValue {
    JsonValue::object([
        ("name", JsonValue::text(&example.name)),
        ("status", number(example.status)),
        ("value", example.value.clone()),
    ])
}

fn error_writing_json(writing: &ErrorWriting) -> JsonValue {
    JsonValue::object([
        ("status", number(writing.status)),
        ("media", JsonValue::text(&writing.media)),
        ("body", JsonValue::Object(writing.body.clone())),
        ("mergeParams", JsonValue::Bool(writing.merge_params)),
        ("noStore", JsonValue::Bool(writing.no_store)),
    ])
}

#[cfg(test)]
mod tests {
    use seampact_json::stringify_json;

    use super::*;

    fn plan_with(
        example: Option<MockExample>,
        errors: IndexMap<String, ErrorAttachment>,
    ) -> MockPlan {
        MockPlan {
            operation: "getTask".to_owned(),
            member: "getTask".to_owned(),
            method: "get".to_owned(),
            route: "/tasks/{id}".to_owned(),
            path: "/tasks/:id".to_owned(),
            shadowed_by: Vec::new(),
            format: "bare".to_owned(),
            successes: vec![SuccessWriting::Empty { status: 204 }],
            errors,
            example,
        }
    }

    #[test]
    fn the_plan_members_keep_the_order_of_the_typescript_object_and_leave_out_an_absent_example() {
        let text = stringify_json(&mock_plan_json(&plan_with(None, IndexMap::new())));

        assert_eq!(
            text,
            r#"{"operation":"getTask","member":"getTask","method":"get","route":"/tasks/{id}","path":"/tasks/:id","shadowedBy":[],"format":"bare","successes":[{"status":204,"shape":"empty"}],"errors":{}}"#
        );
    }

    #[test]
    fn an_example_is_written_as_the_json_stringify_writes_its_numbers_and_keys()
    -> Result<(), Box<dyn std::error::Error>> {
        let value: JsonValue =
            serde_json::from_str(r#"{"b":1e21,"10":0.1,"2":-0,"a":[1.5e-7,100]}"#)
                .map(|parsed: serde_json::Value| JsonValue::try_from(parsed))??;
        let example = MockExample {
            name: "first".to_owned(),
            status: 200,
            value,
        };

        let text = stringify_json(&mock_plan_json(&plan_with(Some(example), IndexMap::new())));

        assert!(
            text.ends_with(r#""example":{"name":"first","status":200,"value":{"2":0,"10":0.1,"b":1e+21,"a":[1.5e-7,100]}}}"#),
            "{text}"
        );

        Ok(())
    }

    #[test]
    fn error_writings_list_array_index_codes_first_then_the_others_in_order() {
        let writing = ErrorWriting {
            status: 404,
            media: "application/json".to_owned(),
            body: JsonObject::new(),
            merge_params: false,
            no_store: true,
        };
        let codes: IndexMap<String, ErrorWriting> = [
            ("b".to_owned(), writing.clone()),
            ("10".to_owned(), writing.clone()),
            ("2".to_owned(), writing),
        ]
        .into_iter()
        .collect();
        let writings: ErrorWritings = [("bare".to_owned(), codes)].into_iter().collect();
        let text = stringify_json(&error_writings_json(&writings));

        let order: Vec<usize> = ["\"2\"", "\"10\"", "\"b\""]
            .iter()
            .filter_map(|key| text.find(key))
            .collect();

        assert_eq!(order.len(), 3);
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{text}");
    }

    #[test]
    fn a_retry_header_is_attached_with_its_name_param_and_unit() {
        let attachment = ErrorAttachment {
            retry_header: Some(crate::error_writings::RetryHeaderAttachment {
                name: "Retry-After".to_owned(),
                param: "retryAfterMs".to_owned(),
                unit: "seconds".to_owned(),
            }),
        };
        let errors: IndexMap<String, ErrorAttachment> = [
            ("api.rate_limited".to_owned(), attachment),
            ("api.not_found".to_owned(), ErrorAttachment::default()),
        ]
        .into_iter()
        .collect();

        assert_eq!(
            stringify_json(&attachments_json(&errors)),
            r#"{"api.rate_limited":{"retryHeader":{"name":"Retry-After","param":"retryAfterMs","unit":"seconds"}},"api.not_found":{}}"#
        );
    }
}
