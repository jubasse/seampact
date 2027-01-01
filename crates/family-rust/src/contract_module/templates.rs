//! The wire templates of the contract as the runtime's constructors write them.

use seampact_ir::{GroupKey, MemberName, ObjectTemplate, Template, TextPart};
use seampact_json::JsonValue;
use seampact_plan::bodies::{NamedRuntimeTemplate, RuntimeTemplate};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use crate::rust_expression::Expression;
use crate::rust_writer::string_literal;

/// Stands for a template that was refused.
const REFUSED_TEMPLATE: &str = "Template::Literal(Literal::Null)";

/// The value of type `Template` that writes what `template`, found at `at`, says.
///
/// A part the runtime does not know is refused at its place.
pub(super) fn template_expression(
    template: &Template,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Expression {
    match template {
        Template::Slot(slot) => Expression::call(
            "Template::Slot",
            vec![slot_path(slot.slot.as_str(), &slot.path)],
        ),
        Template::Text(text) => Expression::call(
            "Template::Text",
            vec![text_parts(&text.parts, &at.below(&["parts"]), refusals)],
        ),
        Template::Literal(literal) => literal_expression(&literal.value, at, refusals),
        Template::Object(object) => object_expression(object, at, refusals),
        Template::Array(array) => {
            let items = array
                .items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    template_expression(item, &at.below_index("items", index), refusals)
                })
                .collect();

            Expression::call("Template::Array", vec![Expression::borrowed_array(items)])
        }
        Template::Each(each) => {
            let item = template_expression(&each.r#as, &at.below(&["as"]), refusals);
            let arguments = vec![text_value(each.of.as_str()), item.borrowed()];

            Expression::call(
                "Template::Each",
                vec![Expression::call("EachTemplate::new", arguments)],
            )
        }
        Template::Group(group) => {
            let key = group_key(&group.by, &at.below(&["by"]), refusals);
            let item = template_expression(&group.r#as, &at.below(&["as"]), refusals);
            let arguments = vec![text_value(group.of.as_str()), key, item.borrowed()];

            Expression::call(
                "Template::Group",
                vec![Expression::call("GroupTemplate::new", arguments)],
            )
        }
        Template::Unknown(unknown) => {
            refusals.unknown_value(&at.below(&["kind"]), unknown.tag());

            Expression::text(REFUSED_TEMPLATE)
        }
    }
}

/// The value of type `Template` that writes what the plan's `template`, found at `at`, says.
pub(super) fn runtime_template_expression(
    template: &RuntimeTemplate,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Expression {
    match template {
        RuntimeTemplate::Slot { slot, path } => {
            Expression::call("Template::Slot", vec![slot_path(slot.as_str(), path)])
        }
        RuntimeTemplate::Literal { value } => literal_expression(value, at, refusals),
        RuntimeTemplate::Each { of, r#as } => {
            let item = runtime_template_expression(r#as, &at.below(&["as"]), refusals);
            let arguments = vec![text_value(of.as_str()), item.borrowed()];

            Expression::call(
                "Template::Each",
                vec![Expression::call("EachTemplate::new", arguments)],
            )
        }
        RuntimeTemplate::Object { members } => {
            let members = members
                .iter()
                .enumerate()
                .map(|(index, member)| {
                    template_member(member, &at.below_index("members", index), refusals)
                })
                .collect();
            let object = Expression::call(
                "ObjectTemplate::new",
                vec![Expression::borrowed_array(members)],
            );

            Expression::call("Template::Object", vec![object])
        }
        // Refused where it was planned, so this text is never printed.
        RuntimeTemplate::Refused => Expression::text(REFUSED_TEMPLATE),
    }
}

/// The value of type `TemplateMember` of a named template of the plan, found at `at`.
pub(super) fn template_member(
    member: &NamedRuntimeTemplate,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Expression {
    let name = Expression::call("MemberName::Fixed", vec![text_value(&member.name)]);
    let value = runtime_template_expression(&member.value, &at.below(&["value"]), refusals);

    Expression::call("TemplateMember::new", vec![name, value])
}

fn object_expression(
    object: &ObjectTemplate,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Expression {
    let mut members = Vec::with_capacity(object.members.len());

    for (index, member) in object.members.iter().enumerate() {
        let member_at = at.below_index("members", index);
        let name = match &member.name {
            MemberName::Text(name) => {
                Expression::call("MemberName::Fixed", vec![text_value(&name.text)])
            }
            MemberName::Slot(name) => {
                Expression::call("MemberName::Slot", vec![slot_path(name.slot.as_str(), &[])])
            }
            MemberName::Unknown(unknown) => {
                refusals.unknown_value(&member_at.below(&["name", "kind"]), unknown.tag());

                continue;
            }
        };
        let value = template_expression(&member.value, &member_at.below(&["value"]), refusals);

        members.push(Expression::call("TemplateMember::new", vec![name, value]));
    }

    let members = Expression::borrowed_array(members);
    let template = match &object.merge {
        Some(slot) => Expression::call(
            "ObjectTemplate::merging",
            vec![
                Expression::call("ObjectTemplate::new", vec![members]),
                text_value(slot.as_str()),
            ],
        ),
        None => Expression::call("ObjectTemplate::new", vec![members]),
    };

    Expression::call("Template::Object", vec![template])
}

fn literal_expression(value: &JsonValue, at: &IrLocation, refusals: &mut Refusals) -> Expression {
    let literal = match value {
        JsonValue::Null => Expression::text("Literal::Null"),
        JsonValue::Bool(boolean) => Expression::call(
            "Literal::Boolean",
            vec![Expression::text(boolean.to_string())],
        ),
        JsonValue::Number(number) => match number.to_string().parse::<i64>() {
            Ok(integer) => Expression::call(
                "Literal::Integer",
                vec![Expression::text(integer.to_string())],
            ),
            // `{:?}` always writes a point or an exponent, which makes it a float in Rust too.
            Err(_) => Expression::call(
                "Literal::Number",
                vec![Expression::text(format!("{:?}", number.to_f64()))],
            ),
        },
        JsonValue::String(text) => Expression::call("Literal::Text", vec![text_value(text)]),
        JsonValue::Array(_) | JsonValue::Object(_) => {
            refusals.add_at_free_places(vec![refuse_not_generated_yet(
                NotGeneratedForm::FormatTemplate,
                "A literal list or object in a template",
                at,
            )]);

            return Expression::text(REFUSED_TEMPLATE);
        }
    };

    Expression::call("Template::Literal", vec![literal])
}

fn group_key(key: &GroupKey, at: &IrLocation, refusals: &mut Refusals) -> Expression {
    match key {
        GroupKey::Slot(slot) => {
            let part = Expression::call(
                "TextPart::Slot",
                vec![slot_path(slot.slot.as_str(), &slot.path)],
            );

            Expression::borrowed_array(vec![part])
        }
        GroupKey::Text(text) => text_parts(&text.parts, &at.below(&["parts"]), refusals),
        GroupKey::Unknown(unknown) => {
            refusals.unknown_value(&at.below(&["kind"]), unknown.tag());

            Expression::borrowed_array(Vec::new())
        }
    }
}

fn text_parts(parts: &[TextPart], at: &IrLocation, refusals: &mut Refusals) -> Expression {
    let mut written = Vec::with_capacity(parts.len());

    for (index, part) in parts.iter().enumerate() {
        match part {
            TextPart::Text(fixed) => {
                written.push(Expression::call(
                    "TextPart::Fixed",
                    vec![text_value(&fixed.text)],
                ));
            }
            TextPart::Slot(slot) => written.push(Expression::call(
                "TextPart::Slot",
                vec![slot_path(slot.slot.as_str(), &slot.path)],
            )),
            TextPart::Unknown(unknown) => {
                let kind_at = at.below(&[&index.to_string(), "kind"]);

                refusals.unknown_value(&kind_at, unknown.tag());
            }
        }
    }

    Expression::borrowed_array(written)
}

fn slot_path(slot: &str, members: &[String]) -> Expression {
    let members = members.iter().map(|member| text_value(member)).collect();

    Expression::call(
        "SlotPath::new",
        vec![text_value(slot), Expression::borrowed_array(members)],
    )
}

/// `text` as a literal.
pub(super) fn text_value(text: &str) -> Expression {
    Expression::text(string_literal(text))
}
