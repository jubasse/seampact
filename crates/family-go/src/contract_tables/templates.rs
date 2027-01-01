//! A template of the contract as the runtime's `Template` value.

use seampact_ir::{MemberName, ObjectTemplate, Template};
use seampact_json::JsonValue;
use seampact_plan::bodies::runtime_template_of;
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use crate::go_literal::string_literal;
use crate::go_value::{keyed_value, one_line_value, one_per_line};

/// The Go value of `template`; a form the runtime cannot write is refused.
pub(super) fn template_literal(
    template: &Template,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> String {
    let mut unrendered = Vec::new();

    // Only its refusals: what it plans drops the slot an object merges.
    let _ = runtime_template_of(template, at, &mut unrendered);
    refusals.add_at_free_places(unrendered);

    node(template, at, refusals)
}

/// The object that writes each datum of `names` under its own name, for a code no template writes.
pub(super) fn by_name_template(names: &[&str]) -> String {
    let members: Vec<String> = names
        .iter()
        .map(|name| {
            let slot = one_line_value(
                "seampact.TemplateSlot",
                &[("Slot".to_owned(), string_literal(name))],
            );

            member_value(name, slot)
        })
        .collect();

    object_literal(&members, None)
}

fn node(template: &Template, at: &IrLocation, refusals: &mut Refusals) -> String {
    match template {
        Template::Slot(slot) => {
            let mut entries = vec![("Slot".to_owned(), string_literal(slot.slot.as_str()))];

            if !slot.path.is_empty() {
                let members: Vec<String> =
                    slot.path.iter().map(|each| string_literal(each)).collect();

                entries.push((
                    "Members".to_owned(),
                    format!("[]string{{{}}}", members.join(", ")),
                ));
            }

            one_line_value("seampact.TemplateSlot", &entries)
        }
        Template::Literal(literal) => fixed(&literal.value, at, refusals),
        Template::Each(each) => keyed_value(
            "seampact.TemplateEach",
            &[
                ("Of".to_owned(), string_literal(each.of.as_str())),
                (
                    "Item".to_owned(),
                    node(&each.r#as, &at.below(&["as"]), refusals),
                ),
            ],
        ),
        Template::Object(object) => object_value(object, at, refusals),
        // Refused above, so the file is never written.
        Template::Text(_) | Template::Array(_) | Template::Group(_) | Template::Unknown(_) => {
            "seampact.TemplateNull{}".to_owned()
        }
    }
}

fn object_value(object: &ObjectTemplate, at: &IrLocation, refusals: &mut Refusals) -> String {
    let members: Vec<String> = object
        .members
        .iter()
        .enumerate()
        .filter_map(|(index, member)| {
            // A computed name is refused above.
            let MemberName::Text(name) = &member.name else {
                return None;
            };
            let value = node(&member.value, &at.below_index("members", index), refusals);

            Some(member_value(&name.text, value))
        })
        .collect();
    let merge = object
        .merge
        .as_ref()
        .map(|slot| string_literal(slot.as_str()));

    object_literal(&members, merge)
}

/// The member `name` of an object, whose value is the Go value `value`.
pub(super) fn member_value(name: &str, value: String) -> String {
    let name = format!("seampact.TemplateText({})", string_literal(name));

    keyed_value(
        "",
        &[("Name".to_owned(), name), ("Value".to_owned(), value)],
    )
}

fn object_literal(members: &[String], merge: Option<String>) -> String {
    let mut entries = vec![(
        "Members".to_owned(),
        one_per_line("[]seampact.TemplateMember{", members, "}"),
    )];

    if let Some(merge) = merge {
        entries.push(("Merge".to_owned(), merge));
    }

    keyed_value("seampact.TemplateObject", &entries)
}

/// The value of a fixed JSON.
fn fixed(value: &JsonValue, at: &IrLocation, refusals: &mut Refusals) -> String {
    match value {
        JsonValue::Null => "seampact.TemplateNull{}".to_owned(),
        JsonValue::Bool(value) => format!("seampact.TemplateBool({value})"),
        JsonValue::Number(number) => {
            format!(
                "seampact.TemplateNumber({})",
                string_literal(&number.to_string())
            )
        }
        JsonValue::String(text) => format!("seampact.TemplateText({})", string_literal(text)),
        JsonValue::Array(items) => {
            let items: Vec<String> = items.iter().map(|item| fixed(item, at, refusals)).collect();

            one_per_line("seampact.TemplateList{", &items, "}")
        }
        JsonValue::Object(object) => {
            // The runtime leaves out an object without a member.
            if object.is_empty() {
                refusals.add_at_free_places(vec![refuse_not_generated_yet(
                    NotGeneratedForm::FormatTemplate,
                    "An empty object written as is",
                    at,
                )]);
            }

            let members: Vec<String> = object
                .iter()
                .map(|(name, value)| member_value(name, fixed(value, at, refusals)))
                .collect();

            object_literal(&members, None)
        }
    }
}
