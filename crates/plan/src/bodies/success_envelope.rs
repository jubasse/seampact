//! The success body around a handler's payload: an item, list or table response written in its
//! format's envelope (`{ data: $payload }` for Laravel), and where the payload or a page's items
//! sit in the body.

use seampact_ir::{ContractIr, Operation, Response, Shape, SuccessShapes, Template};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_inconsistent_ir, refuse_not_generated_yet,
};

use crate::bodies::{AbsentRendering, RuntimeTemplate, absent_rendering, runtime_template_of};
use crate::paging::{ITEMS_SLOT, page_body_location, slot_path, template_slots};
use crate::refusal_code;

const PAYLOAD_SLOT: &str = "payload";
const PAGE_SHAPE: &str = "page";
const EMPTY_SHAPE: &str = "empty";

// The slots an item, list or table envelope may write that the boundary fills; `$meta` is the
// format's, empty while format meta members are refused.
const RENDERED_ENVELOPE_SLOTS: [&str; 4] = [PAYLOAD_SLOT, "status", "path", "meta"];

/// The response entry members of a success body: its envelope, and where the payload sits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuccessEnvelope {
    /// The envelope around the payload; `None` for a bare payload, a page, an empty response or a
    /// refused envelope.
    pub envelope: Option<EnvelopeTemplate>,
    /// The members leading from the body to the payload, or to a page's items; empty for a bare
    /// payload.
    pub payload_path: Vec<String>,
}

/// The format's envelope of an item, list or table body, as the runtime renders it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvelopeTemplate {
    /// The body template, which writes `$payload` under named members.
    pub body: RuntimeTemplate,
    /// How the format renders an absent member.
    pub absent: AbsentRendering,
}

/// The success body of `response`: the format's envelope and where the payload sits, or where a
/// page's items sit in `page_body`; what the format cannot render is pushed on `refusals`.
#[must_use]
pub fn success_envelope(
    ir: &ContractIr,
    operation: &Operation,
    response: &Response,
    page_body: Option<&Template>,
    refusals: &mut Vec<Refusal>,
) -> SuccessEnvelope {
    let format = ir.formats.get(operation.format.as_str());
    let format_location = IrLocation::root().below(&["formats", operation.format.as_str()]);
    let bare = SuccessEnvelope {
        envelope: None,
        payload_path: Vec::new(),
    };

    let Some(format) = format else {
        return bare;
    };

    if response.body.is_none() || response.shape.as_str() == EMPTY_SHAPE {
        return bare;
    }

    if !format.meta.is_empty() {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatMeta,
            "The format's meta members",
            &format_location.below(&["meta"]),
        ));
    }

    let shape_name = response.shape.as_str();
    let shape_location = format_location.below(&["success", shape_name]);

    let Some(shape) = shape_of(&format.success, shape_name) else {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::FORMAT_SUCCESS_SHAPE,
            &format!("The format has no '{shape_name}' success shape"),
            &shape_location,
        ));

        return bare;
    };

    if !shape.headers.is_empty() {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatSuccessHeaders,
            "A success format header",
            &shape_location.below(&["headers"]),
        ));
    }

    if shape_name == PAGE_SHAPE {
        return SuccessEnvelope {
            envelope: None,
            payload_path: page_items_path(page_body, &page_body_location(ir, operation), refusals),
        };
    }

    let absent = absent_rendering(
        &format.absent,
        &format_location.below(&["absent"]),
        refusals,
    );

    envelope_of(
        &shape.body,
        absent,
        &shape_location.below(&["body"]),
        refusals,
    )
}

fn shape_of<'success>(success: &'success SuccessShapes, shape: &str) -> Option<&'success Shape> {
    match shape {
        "item" => Some(&success.item),
        "table" => Some(&success.table),
        "list" => Some(&success.list),
        "page" => Some(&success.page),
        _ => None,
    }
}

fn envelope_of(
    body: &Template,
    absent: AbsentRendering,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SuccessEnvelope {
    let Some(payload_path) = slot_path(body, PAYLOAD_SLOT) else {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatSuccessEnvelope,
            "A success envelope that does not write `$payload` under named members",
            location,
        ));

        return SuccessEnvelope {
            envelope: None,
            payload_path: Vec::new(),
        };
    };

    if payload_path.is_empty() {
        return SuccessEnvelope {
            envelope: None,
            payload_path,
        };
    }

    for slot in template_slots(body) {
        if RENDERED_ENVELOPE_SLOTS.contains(&slot) {
            continue;
        }

        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatSuccessSlot,
            &format!("The success envelope slot '${slot}'"),
            location,
        ));
    }

    SuccessEnvelope {
        envelope: Some(EnvelopeTemplate {
            body: runtime_template_of(body, location, refusals),
            absent,
        }),
        payload_path,
    }
}

fn page_items_path(
    page_body: Option<&Template>,
    body_location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Vec<String> {
    let items_path = page_body.and_then(|body| slot_path(body, ITEMS_SLOT));

    if let Some(items_path) = items_path {
        return items_path;
    }

    refusals.push(refuse_not_generated_yet(
        NotGeneratedForm::PagingResponseItems,
        "A page body that does not write `$items` under named members",
        body_location,
    ));

    Vec::new()
}

#[cfg(test)]
mod tests {
    use seampact_ir::Slot;
    use seampact_target_testing::{TestResult, json_at_mut, reference_ir_with};
    use serde_json::{Value, json};

    use super::*;
    use crate::bodies::NamedRuntimeTemplate;
    use crate::paging::page_body_template;
    use crate::test_support::reference_ir;

    const GET_TASK: usize = 7;
    const LIST_TASKS: usize = 11;

    fn slot(name: &str) -> Value {
        json!({ "kind": "slot", "slot": name, "path": [] })
    }

    fn named_member(name: &str, value: Value) -> Value {
        let mut member = json!({ "name": { "kind": "text", "text": name } });

        member["value"] = value;

        member
    }

    fn with_item_body(body: Value) -> TestResult<ContractIr> {
        reference_ir_with("tasks", |document| {
            *json_at_mut(document, "/formats/bare/success/item/body")? = body;

            Ok(())
        })
    }

    fn envelope_for(
        ir: &ContractIr,
        operation_index: usize,
    ) -> TestResult<(SuccessEnvelope, Vec<Refusal>)> {
        let operation = ir.operations.get(operation_index).ok_or("no operation")?;
        let response = operation.responses.first().ok_or("no response")?;
        let mut refusals = Vec::new();

        let envelope = success_envelope(
            ir,
            operation,
            response,
            page_body_template(ir, operation),
            &mut refusals,
        );

        Ok((envelope, refusals))
    }

    fn codes(refusals: &[Refusal]) -> Vec<&str> {
        refusals
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect()
    }

    #[test]
    fn a_bare_format_has_no_envelope_and_an_empty_payload_path() -> TestResult {
        let (envelope, refusals) = envelope_for(&reference_ir(), GET_TASK)?;

        assert_eq!(refusals, []);
        assert_eq!(
            envelope,
            SuccessEnvelope {
                envelope: None,
                payload_path: Vec::new()
            }
        );

        Ok(())
    }

    #[test]
    fn a_payload_under_named_members_is_an_envelope_with_its_path() -> TestResult {
        let ir = with_item_body(json!({
            "kind": "object",
            "members": [
                named_member("data", slot("payload")),
                named_member("status", slot("status")),
                named_member("version", json!({ "kind": "literal", "value": 2 })),
            ],
        }))?;

        let (envelope, refusals) = envelope_for(&ir, GET_TASK)?;

        assert_eq!(refusals, []);
        assert_eq!(envelope.payload_path, ["data"]);
        assert_eq!(
            envelope.envelope,
            Some(EnvelopeTemplate {
                body: RuntimeTemplate::Object {
                    members: vec![
                        NamedRuntimeTemplate {
                            name: "data".to_owned(),
                            value: RuntimeTemplate::Slot {
                                slot: Slot::new("payload".to_owned()),
                                path: Vec::new()
                            },
                        },
                        NamedRuntimeTemplate {
                            name: "status".to_owned(),
                            value: RuntimeTemplate::Slot {
                                slot: Slot::new("status".to_owned()),
                                path: Vec::new()
                            },
                        },
                        NamedRuntimeTemplate {
                            name: "version".to_owned(),
                            value: RuntimeTemplate::Literal {
                                value: seampact_json::JsonValue::Number(
                                    seampact_json::JsonNumber::from_i64(2)
                                ),
                            },
                        },
                    ]
                },
                absent: AbsentRendering::Omit,
            })
        );

        Ok(())
    }

    #[test]
    fn a_slot_the_boundary_does_not_fill_is_refused_once_per_use() -> TestResult {
        let ir = with_item_body(json!({
            "kind": "object",
            "members": [
                named_member("data", slot("payload")),
                named_member("one", slot("resource")),
                named_member("two", slot("resource")),
            ],
        }))?;

        let (envelope, refusals) = envelope_for(&ir, GET_TASK)?;

        assert_eq!(envelope.payload_path, ["data"]);
        assert_eq!(
            codes(&refusals),
            [
                "format.success.slot.unsupported",
                "format.success.slot.unsupported"
            ]
        );
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/formats/bare/success/item/body")
        );
        assert!(
            refusals[0]
                .message
                .starts_with("The success envelope slot '$resource'")
        );

        Ok(())
    }

    #[test]
    fn an_envelope_that_does_not_write_the_payload_is_refused_and_the_payload_is_bare() -> TestResult
    {
        let ir = with_item_body(json!({
            "kind": "object",
            "members": [named_member("data", slot("status"))],
        }))?;

        let (envelope, refusals) = envelope_for(&ir, GET_TASK)?;

        assert_eq!(codes(&refusals), ["format.success.envelope.unsupported"]);
        assert_eq!(
            envelope,
            SuccessEnvelope {
                envelope: None,
                payload_path: Vec::new()
            }
        );

        Ok(())
    }

    #[test]
    fn a_template_the_runtime_cannot_render_is_refused_where_the_envelope_walk_reaches_it()
    -> TestResult {
        let ir = with_item_body(json!({
            "kind": "object",
            "members": [
                named_member("data", slot("payload")),
                named_member("note", json!({ "kind": "array", "items": [] })),
                { "name": { "kind": "slot", "slot": "key" }, "value": slot("status") },
            ],
        }))?;

        let (envelope, refusals) = envelope_for(&ir, GET_TASK)?;

        assert_eq!(
            codes(&refusals),
            [
                "format.template.unsupported",
                "format.memberName.unsupported"
            ]
        );
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/formats/bare/success/item/body/members/1")
        );
        assert_eq!(
            refusals[1].member.as_deref(),
            Some("/formats/bare/success/item/body/members/2")
        );
        assert!(refusals[0].message.starts_with("A 'array' template"));

        let members = match envelope.envelope.map(|envelope| envelope.body) {
            Some(RuntimeTemplate::Object { members }) => members,
            other => return Err(format!("expected an object, got {other:?}").into()),
        };
        assert_eq!(
            members
                .iter()
                .map(|member| member.name.as_str())
                .collect::<Vec<_>>(),
            ["data", "note"]
        );
        assert_eq!(members[1].value, RuntimeTemplate::Refused);

        Ok(())
    }

    #[test]
    fn the_formats_meta_members_and_success_headers_are_refused_by_name() -> TestResult {
        let ir = reference_ir_with("tasks", |document| {
            *json_at_mut(document, "/formats/bare/meta")? = json!({
                "requestId": {
                    "type": { "kind": "scalar", "type": "string", "refinements": {} },
                    "fill": "traceId",
                },
            });
            *json_at_mut(document, "/formats/bare/success/item/headers")? =
                json!([{ "name": "X-Format", "value": { "kind": "literal", "value": "bare" } }]);

            Ok(())
        })?;

        let (_, refusals) = envelope_for(&ir, GET_TASK)?;

        assert_eq!(
            codes(&refusals),
            [
                "format.meta.unsupported",
                "format.success.headers.unsupported"
            ]
        );
        assert_eq!(refusals[0].member.as_deref(), Some("/formats/bare/meta"));
        assert_eq!(
            refusals[1].member.as_deref(),
            Some("/formats/bare/success/item/headers")
        );

        Ok(())
    }

    #[test]
    fn a_response_shape_the_format_has_no_success_shape_for_is_an_inconsistent_ir() -> TestResult {
        let ir = reference_ir_with("tasks", |document| {
            *json_at_mut(document, "/operations/7/responses/0/shape")? = json!("binary");

            Ok(())
        })?;

        let (envelope, refusals) = envelope_for(&ir, GET_TASK)?;

        assert_eq!(codes(&refusals), ["format.success.shape"]);
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/formats/bare/success/binary")
        );
        assert!(
            refusals[0]
                .message
                .starts_with("The format has no 'binary' success shape")
        );
        assert_eq!(envelope.envelope, None);

        Ok(())
    }

    #[test]
    fn an_unknown_absent_is_refused_and_rendered_as_omit() -> TestResult {
        let ir = reference_ir_with("tasks", |document| {
            *json_at_mut(document, "/formats/bare/absent")? = json!("undefined");
            *json_at_mut(document, "/formats/bare/success/item/body")? = json!({
                "kind": "object",
                "members": [named_member("data", slot("payload"))],
            });

            Ok(())
        })?;

        let (envelope, refusals) = envelope_for(&ir, GET_TASK)?;

        assert_eq!(codes(&refusals), ["ir.value.unknown"]);
        assert_eq!(refusals[0].member.as_deref(), Some("/formats/bare/absent"));
        assert_eq!(
            envelope.envelope.map(|envelope| envelope.absent),
            Some(AbsentRendering::Omit)
        );

        Ok(())
    }

    #[test]
    fn a_response_without_a_body_or_a_format_is_bare() -> TestResult {
        let no_body = reference_ir_with("tasks", |document| {
            json_at_mut(document, "/operations/7/responses/0")?
                .as_object_mut()
                .ok_or("no response")?
                .remove("body");

            Ok(())
        })?;
        let no_format = reference_ir_with("tasks", |document| {
            *json_at_mut(document, "/operations/7/format")? = json!("missing");

            Ok(())
        })?;

        for ir in [no_body, no_format] {
            let (envelope, refusals) = envelope_for(&ir, GET_TASK)?;

            assert_eq!(refusals, []);
            assert_eq!(envelope.payload_path, Vec::<String>::new());
        }

        Ok(())
    }

    #[test]
    fn a_page_reports_where_its_items_sit_in_the_page_body() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |_| Ok(()))?;

        let (envelope, refusals) = envelope_for(&ir, 0)?;

        assert_eq!(refusals, []);
        assert_eq!(envelope.envelope, None);
        assert_eq!(envelope.payload_path, ["data"]);

        let (bare_page, bare_refusals) = envelope_for(&reference_ir(), LIST_TASKS)?;

        assert_eq!(bare_refusals, []);
        assert_eq!(bare_page.payload_path, Vec::<String>::new());

        Ok(())
    }

    #[test]
    fn a_page_body_that_does_not_write_the_items_is_refused_at_the_page_body() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |document| {
            *json_at_mut(document, "/pagings/cappedPages/response/body")? = json!({
                "kind": "object",
                "members": [named_member("data", slot("more"))],
            });

            Ok(())
        })?;

        let (envelope, refusals) = envelope_for(&ir, 0)?;

        assert_eq!(codes(&refusals), ["paging.response.items.unsupported"]);
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/pagings/cappedPages/response/body")
        );
        assert_eq!(envelope.payload_path, Vec::<String>::new());

        Ok(())
    }
}
