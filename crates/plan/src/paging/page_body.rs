//! The page body, meta members and headers of a paging style, as the boundary runtime renders
//! them from the response roles.

use indexmap::IndexSet;
use seampact_ir::{
    ContractIr, HeaderTemplate, Operation, PagingPosition, PagingStyle, Slot, Template,
};
use seampact_json::JsonValue;
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_inconsistent_ir, refuse_not_generated_yet,
};

use super::template_slots::template_slots;
use crate::bodies::{NamedRuntimeTemplate, RuntimeTemplate, runtime_template_of};
use crate::refusal_code;

pub(crate) const ITEMS_SLOT: &str = "items";
const PAGE_SLOT: &str = "page";

// The page slots whose value is an array or an object, never a header value.
const STRUCTURED_PAGE_SLOTS: [&str; 2] = [ITEMS_SLOT, "meta"];

// The slots a page template may write that the boundary fills: the response roles, the request
// path and status, and the format's `$meta`. `resource` and `collection` are not rendered yet.
const RENDERED_PAGE_SLOTS: [&str; 21] = [
    "items",
    "nextCursor",
    "previousCursor",
    "more",
    "page",
    "offset",
    "limit",
    "from",
    "to",
    "total",
    "totalPages",
    "self",
    "first",
    "previous",
    "next",
    "last",
    "nextSince",
    "complete",
    "path",
    "status",
    "meta",
];

/// The page body of the operation's paging style, else its format's page body; `None` when the
/// operation's format is not declared.
#[must_use]
pub fn page_body_template<'ir>(
    ir: &'ir ContractIr,
    operation: &Operation,
) -> Option<&'ir Template> {
    if let Some(body) = declared_style(ir, operation).and_then(|style| style.response.body.as_ref())
    {
        return Some(body);
    }

    ir.formats
        .get(operation.format.as_str())
        .map(|format| &format.success.page.body)
}

/// Where [`page_body_template`] reads the page body from.
#[must_use]
pub fn page_body_location(ir: &ContractIr, operation: &Operation) -> IrLocation {
    let api_location = IrLocation::root();

    match declared_style(ir, operation) {
        Some(style) if style.response.body.is_some() => {
            api_location.below(&["pagings", style.id.as_str(), "response", "body"])
        }
        _ => api_location.below(&[
            "formats",
            operation.format.as_str(),
            "success",
            "page",
            "body",
        ]),
    }
}

fn declared_style<'ir>(ir: &'ir ContractIr, operation: &Operation) -> Option<&'ir PagingStyle> {
    let style_id = operation.paging.as_ref()?.style.as_ref()?;

    ir.pagings.get(style_id.as_str())
}

/// The page body the style renders, pushing the refusals of what it cannot render.
pub(super) fn page_body(
    ir: &ContractIr,
    operation: &Operation,
    style: &PagingStyle,
    refusals: &mut Vec<Refusal>,
) -> RuntimeTemplate {
    let body = page_body_template(ir, operation);
    let location = page_body_location(ir, operation);

    let Some(body) = body else {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::FORMAT_UNRESOLVED,
            &format!("The format '{}' is not declared", operation.format),
            &location,
        ));

        return RuntimeTemplate::Slot {
            slot: Slot::from_static(ITEMS_SLOT),
            path: Vec::new(),
        };
    };

    page_template_value(style, body, &location, refusals)
}

/// A named page template, its value at `<location>/value`.
pub(super) fn page_template(
    style: &PagingStyle,
    name: &str,
    value: &Template,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> NamedRuntimeTemplate {
    NamedRuntimeTemplate {
        name: name.to_owned(),
        value: page_template_value(style, value, &location.below(&["value"]), refusals),
    }
}

/// A page header, refused when its value is an object or an array.
pub(super) fn page_header_template(
    style: &PagingStyle,
    header: &HeaderTemplate,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> NamedRuntimeTemplate {
    if !is_scalar_template(&header.value) {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::PagingResponseHeader,
            &format!(
                "The header '{}' of the paging style '{}', written from an object or an array,",
                header.name, style.id
            ),
            &location.below(&["value"]),
        ));
    }

    page_template(style, &header.name, &header.value, location, refusals)
}

fn is_scalar_template(node: &Template) -> bool {
    match node {
        Template::Text(_) => true,
        Template::Literal(literal) => {
            !matches!(literal.value, JsonValue::Array(_) | JsonValue::Object(_))
        }
        Template::Slot(slot) => {
            !slot.path.is_empty() || !STRUCTURED_PAGE_SLOTS.contains(&slot.slot.as_str())
        }
        _ => false,
    }
}

fn page_template_value(
    style: &PagingStyle,
    node: &Template,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> RuntimeTemplate {
    // An offset kind has no page number of its own: its base is not declared.
    let unrendered_slots: Vec<&str> = template_slots(node)
        .into_iter()
        .collect::<IndexSet<&str>>()
        .into_iter()
        .filter(|slot| {
            !RENDERED_PAGE_SLOTS.contains(slot)
                || (*slot == PAGE_SLOT && style.position == PagingPosition::Offset)
        })
        .collect();

    if !unrendered_slots.is_empty() {
        let written_slots: Vec<String> = unrendered_slots
            .iter()
            .map(|slot| format!("'${slot}'"))
            .collect();

        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::PagingResponseSlot,
            &format!(
                "The page slots {} of the paging style '{}'",
                written_slots.join(", "),
                style.id
            ),
            location,
        ));
    }

    runtime_template_of(node, location, refusals)
}

#[cfg(test)]
mod tests {
    use seampact_target_testing::{TestResult, reference_ir_with};
    use serde_json::json;

    use super::*;
    use crate::test_support::reference_ir;

    fn template(value: serde_json::Value) -> Template {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn the_style_body_is_read_before_the_format_body() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |_| Ok(()))?;
        let operation = ir.operations.first().ok_or("no operation")?;

        assert_eq!(
            page_body_template(&ir, operation).map(Template::tag),
            Some("object")
        );
        assert_eq!(
            page_body_location(&ir, operation).member,
            "/pagings/cappedPages/response/body"
        );

        Ok(())
    }

    #[test]
    fn a_style_without_a_body_adds_to_the_format_page_body() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |document| {
            document["pagings"]["cappedPages"]["response"]
                .as_object_mut()
                .ok_or("no response")?
                .remove("body");

            Ok(())
        })?;
        let operation = ir.operations.first().ok_or("no operation")?;

        assert_eq!(
            page_body_template(&ir, operation).map(Template::tag),
            Some("slot")
        );
        assert_eq!(
            page_body_location(&ir, operation).member,
            "/formats/bare/success/page/body"
        );

        Ok(())
    }

    #[test]
    fn an_operation_without_a_style_or_a_format_has_no_page_body() -> TestResult {
        let ir = reference_ir();
        let mut operation = ir.operations.first().ok_or("no operation")?.clone();

        assert_eq!(
            page_body_template(&ir, &operation).map(Template::tag),
            Some("slot")
        );

        operation.format = seampact_ir::FormatId::new("missing".to_owned());

        assert_eq!(page_body_template(&ir, &operation), None);

        Ok(())
    }

    #[test]
    fn a_header_value_is_scalar_unless_it_is_an_object_an_array_or_a_structured_slot() {
        let scalar = [
            json!({ "kind": "text", "parts": [] }),
            json!({ "kind": "literal", "value": "x" }),
            json!({ "kind": "literal", "value": null }),
            json!({ "kind": "literal", "value": 3 }),
            json!({ "kind": "slot", "slot": "total", "path": [] }),
            json!({ "kind": "slot", "slot": "items", "path": ["0"] }),
        ];
        let structured = [
            json!({ "kind": "literal", "value": [] }),
            json!({ "kind": "literal", "value": {} }),
            json!({ "kind": "slot", "slot": "items", "path": [] }),
            json!({ "kind": "slot", "slot": "meta", "path": [] }),
            json!({ "kind": "object", "members": [] }),
            json!({ "kind": "array", "items": [] }),
            json!({ "kind": "each", "of": "items", "as": { "kind": "slot", "slot": "item", "path": [] } }),
            json!({ "kind": "later" }),
        ];

        for value in scalar {
            assert!(is_scalar_template(&template(value.clone())), "{value}");
        }

        for value in structured {
            assert!(!is_scalar_template(&template(value.clone())), "{value}");
        }
    }
}
