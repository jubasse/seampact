//! The route table values of what the plan holds typed: a template as the runtime renders it, a
//! paging entry, a success envelope and a response header.

use seampact_ir::Template;
use seampact_json::JsonValue;
use seampact_plan::bodies::{
    AbsentRendering, EnvelopeTemplate, NamedRuntimeTemplate, RuntimeTemplate, SuccessEnvelope,
    runtime_template_of,
};
use seampact_plan::headers::ResponseHeaderEntry;
use seampact_plan::paging::PagingEntry;
use seampact_target::{IrLocation, Refusal};

use crate::route_table_source::{SourceValue, json_value};

/// The IR template `node` as the route table holds it; a template the runtime cannot render is
/// pushed on `refusals` at `location` and held as an empty text.
pub fn template_value(
    node: &Template,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    runtime_template_value(&runtime_template_of(node, location, refusals))
}

fn runtime_template_value(template: &RuntimeTemplate) -> SourceValue {
    match template {
        RuntimeTemplate::Slot { slot, path } => SourceValue::object([
            ("kind", SourceValue::text("slot")),
            ("slot", SourceValue::text(slot.as_str())),
            ("path", text_list(path)),
        ]),
        RuntimeTemplate::Literal { value } => SourceValue::object([
            ("kind", SourceValue::text("literal")),
            ("value", literal_value(value)),
        ]),
        RuntimeTemplate::Each { of, r#as } => SourceValue::object([
            ("kind", SourceValue::text("each")),
            ("of", SourceValue::text(of.as_str())),
            ("as", runtime_template_value(r#as)),
        ]),
        RuntimeTemplate::Object { members } => SourceValue::object([
            ("kind", SourceValue::text("object")),
            ("members", named_templates_value(members)),
        ]),
        RuntimeTemplate::Refused => SourceValue::object([
            ("kind", SourceValue::text("text")),
            ("text", SourceValue::text("")),
        ]),
    }
}

// A literal is JSON written as is, `null` included.
fn literal_value(value: &JsonValue) -> SourceValue {
    json_value(Some(value))
}

fn text_list(items: &[String]) -> SourceValue {
    SourceValue::List(items.iter().map(SourceValue::text).collect())
}

fn named_templates_value(members: &[NamedRuntimeTemplate]) -> SourceValue {
    SourceValue::List(
        members
            .iter()
            .map(|member| {
                SourceValue::object([
                    ("name", SourceValue::text(&member.name)),
                    ("value", runtime_template_value(&member.value)),
                ])
            })
            .collect(),
    )
}

fn optional_integer(value: Option<i64>) -> SourceValue {
    value.map_or(SourceValue::Undefined, SourceValue::integer)
}

fn absent_value(absent: AbsentRendering) -> SourceValue {
    SourceValue::text(absent.as_str())
}

/// The paging entry as the route table holds it.
#[must_use]
pub fn paging_entry_value(entry: &PagingEntry) -> SourceValue {
    let handler_result = entry
        .handler_result
        .iter()
        .map(|member| SourceValue::text(member.as_str()))
        .collect();
    let links = entry
        .links
        .iter()
        .map(|link| {
            SourceValue::object([
                ("rel", SourceValue::text(&link.rel)),
                ("role", SourceValue::text(link.role.as_str())),
            ])
        })
        .collect();

    SourceValue::object([
        ("position", SourceValue::text(entry.position.as_str())),
        ("positionParam", SourceValue::text(&entry.position_param)),
        (
            "beforeParam",
            SourceValue::optional_text(entry.before_param.as_deref()),
        ),
        ("base", SourceValue::integer(entry.base)),
        (
            "limitParam",
            SourceValue::optional_text(entry.limit_param.as_deref()),
        ),
        ("defaultLimit", optional_integer(entry.default_limit)),
        ("clampedLimit", optional_integer(entry.clamped_limit)),
        ("handlerResult", SourceValue::List(handler_result)),
        ("absent", absent_value(entry.absent)),
        ("body", runtime_template_value(&entry.body)),
        ("meta", named_templates_value(&entry.meta)),
        ("headers", named_templates_value(&entry.headers)),
        ("links", SourceValue::List(links)),
    ])
}

/// The `envelope` and `payloadPath` members of a response entry, in that order.
#[must_use]
pub fn success_envelope_members(success: &SuccessEnvelope) -> [(&'static str, SourceValue); 2] {
    let envelope = success
        .envelope
        .as_ref()
        .map_or(SourceValue::Undefined, envelope_value);

    [
        ("envelope", envelope),
        ("payloadPath", text_list(&success.payload_path)),
    ]
}

fn envelope_value(envelope: &EnvelopeTemplate) -> SourceValue {
    SourceValue::object([
        ("body", runtime_template_value(&envelope.body)),
        ("absent", absent_value(envelope.absent)),
    ])
}

/// A response header as the route table holds it.
#[must_use]
pub fn response_header_value(entry: &ResponseHeaderEntry) -> SourceValue {
    match entry {
        ResponseHeaderEntry::Text { name, value } => SourceValue::object([
            ("kind", SourceValue::text("text")),
            ("name", SourceValue::text(name)),
            ("value", SourceValue::text(value)),
        ]),
        ResponseHeaderEntry::SuccessorLink { name, path, rel } => SourceValue::object([
            ("kind", SourceValue::text("successorLink")),
            ("name", SourceValue::text(name)),
            ("path", SourceValue::text(path)),
            ("rel", SourceValue::text(rel)),
        ]),
        ResponseHeaderEntry::EntityTag { name, field } => SourceValue::object([
            ("kind", SourceValue::text("entityTag")),
            ("name", SourceValue::text(name)),
            ("field", SourceValue::text(field)),
        ]),
    }
}

#[cfg(test)]
mod tests;
