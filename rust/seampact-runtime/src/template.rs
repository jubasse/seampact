//! The wire templates of a contract's formats, filled with the values of one reply.

use serde_json::{Map, Value};

use crate::canonical_json;

/// The slot `Each` and `Group` bind to the element they render.
const ITEM_SLOT: &str = "item";

/// A value of the reply: a slot, and the members that lead from it to the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SlotPath {
    slot: &'static str,
    members: &'static [&'static str],
}

impl SlotPath {
    /// The value of a slot, or of the member the names lead to inside it.
    #[must_use]
    pub const fn new(slot: &'static str, members: &'static [&'static str]) -> Self {
        Self { slot, members }
    }

    fn read<'slots>(&self, scope: Scope<'slots>) -> Option<&'slots Value> {
        self.members
            .iter()
            .try_fold(scope.slot(self.slot)?, |value, member| value.get(member))
    }
}

/// A piece of a text a template composes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextPart {
    /// Fixed text.
    Fixed(&'static str),
    /// A string, a number or a boolean of the reply.
    Slot(SlotPath),
}

/// A fixed value a template writes.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Literal {
    /// `null`.
    Null,
    /// A boolean.
    Boolean(bool),
    /// An integer.
    Integer(i64),
    /// A number with a fraction.
    Number(f64),
    /// A string.
    Text(&'static str),
}

impl Literal {
    fn value(self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Boolean(boolean) => Value::from(boolean),
            Self::Integer(integer) => Value::from(integer),
            Self::Number(number) => Value::from(number),
            Self::Text(text) => Value::from(text),
        }
    }
}

/// How a template names a member of an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MemberName {
    /// Always this name.
    Fixed(&'static str),
    /// The string or the number of a slot; the member is left out when it has none.
    Slot(SlotPath),
}

/// A member of an object a template writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TemplateMember {
    name: MemberName,
    value: Template,
}

impl TemplateMember {
    /// A member and the template of its value.
    #[must_use]
    pub const fn new(name: MemberName, value: Template) -> Self {
        Self { name, value }
    }
}

/// The members of an object a template writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectTemplate {
    members: &'static [TemplateMember],
    merge: Option<&'static str>,
}

impl ObjectTemplate {
    /// An object with those members.
    #[must_use]
    pub const fn new(members: &'static [TemplateMember]) -> Self {
        Self {
            members,
            merge: None,
        }
    }

    /// The same joined by the members of the object in a slot, which win over those of the same name.
    #[must_use]
    pub const fn merging(mut self, slot: &'static str) -> Self {
        self.merge = Some(slot);

        self
    }
}

/// What a template writes for each element of a slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EachTemplate {
    of: &'static str,
    item: &'static Template,
}

impl EachTemplate {
    /// The slot that holds the elements, and the template read with the slot `item` holding one of them.
    #[must_use]
    pub const fn new(of: &'static str, item: &'static Template) -> Self {
        Self { of, item }
    }
}

/// What a template writes for each element of a slot, and the key it goes under.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupTemplate {
    of: &'static str,
    by: &'static [TextPart],
    item: &'static Template,
}

impl GroupTemplate {
    /// The slot that holds the elements, then the key and the template read with the slot `item` holding one of them.
    ///
    /// An element without a key is dropped.
    #[must_use]
    pub const fn new(of: &'static str, by: &'static [TextPart], item: &'static Template) -> Self {
        Self { of, by, item }
    }
}

/// How a format writes a member that has no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AbsentMember {
    /// The member is left out.
    Omitted,
    /// The member is `null`.
    Null,
}

/// The JSON a wire format writes, with slots for the values of a reply.
///
/// A slot the reply does not fill has no value, which differs from one filled with `null`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Template {
    /// A value of the reply as it is.
    Slot(SlotPath),
    /// The parts one after the other; no value when one of them has none.
    Text(&'static [TextPart]),
    /// A fixed value.
    Literal(Literal),
    /// An object; no value when no member has one.
    Object(ObjectTemplate),
    /// The templates that have a value, in order.
    Array(&'static [Template]),
    /// An array of what `item` writes for each element of a slot.
    Each(EachTemplate),
    /// An object of arrays: what `item` writes for each element, under the element's key.
    Group(GroupTemplate),
}

impl Template {
    /// The value written at the top of a body or of an error's parameters: `{}` when it has none.
    pub(crate) fn render(&self, slots: &Map<String, Value>, absent: AbsentMember) -> Value {
        self.render_value(slots, absent)
            .unwrap_or_else(|| Value::Object(Map::new()))
    }

    /// The value written over the slots of a reply, `None` when it has none.
    pub(crate) fn render_value(
        &self,
        slots: &Map<String, Value>,
        absent: AbsentMember,
    ) -> Option<Value> {
        self.render_in(Scope { slots, item: None }, absent)
    }

    fn render_in(&self, scope: Scope<'_>, absent: AbsentMember) -> Option<Value> {
        match self {
            Self::Slot(path) => path.read(scope).cloned(),
            Self::Text(parts) => text(parts, scope).map(Value::String),
            Self::Literal(literal) => Some(literal.value()),
            Self::Object(ObjectTemplate { members, merge }) => {
                object(members, *merge, scope, absent)
            }
            Self::Array(items) => Some(
                items
                    .iter()
                    .filter_map(|item| item.render_in(scope, absent))
                    .collect(),
            ),
            Self::Each(EachTemplate { of, item }) => Some(
                scope
                    .elements(of)?
                    .filter_map(|element| item.render_in(element, absent))
                    .collect(),
            ),
            Self::Group(GroupTemplate { of, by, item }) => {
                Some(group(scope.elements(of)?, by, item, absent))
            }
        }
    }
}

/// The values a template reads: the reply's, and the element an `Each` or a `Group` is at.
#[derive(Clone, Copy)]
struct Scope<'slots> {
    slots: &'slots Map<String, Value>,
    item: Option<&'slots Value>,
}

impl<'slots> Scope<'slots> {
    fn slot(self, name: &str) -> Option<&'slots Value> {
        match self.item {
            Some(item) if name == ITEM_SLOT => Some(item),
            _ => self.slots.get(name),
        }
    }

    fn elements(self, slot: &str) -> Option<impl Iterator<Item = Self> + use<'slots>> {
        let elements = self.slot(slot)?.as_array()?;

        Some(elements.iter().map(move |element| Self {
            item: Some(element),
            ..self
        }))
    }
}

fn object(
    members: &[TemplateMember],
    merge: Option<&str>,
    scope: Scope<'_>,
    absent: AbsentMember,
) -> Option<Value> {
    let mut object = Map::new();

    for member in members {
        let Some(name) = member_name(&member.name, scope) else {
            continue;
        };

        match (member.value.render_in(scope, absent), absent) {
            (Some(value), _) => object.insert(name, value),
            (None, AbsentMember::Null) => object.insert(name, Value::Null),
            (None, AbsentMember::Omitted) => None,
        };
    }

    let merged = merge.and_then(|slot| scope.slot(slot)?.as_object());

    for (name, value) in merged.into_iter().flatten() {
        object.insert(name.clone(), value.clone());
    }

    (!object.is_empty()).then_some(Value::Object(object))
}

fn member_name(name: &MemberName, scope: Scope<'_>) -> Option<String> {
    match name {
        MemberName::Fixed(name) => Some((*name).to_owned()),
        MemberName::Slot(path) => scalar_text(path.read(scope)?),
    }
}

fn group<'slots>(
    elements: impl Iterator<Item = Scope<'slots>>,
    by: &[TextPart],
    item: &Template,
    absent: AbsentMember,
) -> Value {
    let mut groups: Map<String, Value> = Map::new();

    for element in elements {
        let (Some(key), Some(value)) = (text(by, element), item.render_in(element, absent)) else {
            continue;
        };

        let group = groups
            .entry(key)
            .or_insert_with(|| Value::Array(Vec::new()));

        if let Value::Array(values) = group {
            values.push(value);
        }
    }

    Value::Object(groups)
}

fn text(parts: &[TextPart], scope: Scope<'_>) -> Option<String> {
    parts
        .iter()
        .map(|part| match part {
            TextPart::Fixed(text) => Some((*text).to_owned()),
            TextPart::Slot(path) => scalar_text(path.read(scope)?),
        })
        .collect()
}

/// A string as it is, an integer by every digit the body writes, another number or a boolean as JavaScript writes it;
/// nothing else reads as text.
pub(crate) fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) if number.is_i64() || number.is_u64() => Some(number.to_string()),
        Value::Number(_) | Value::Bool(_) => Some(canonical_json::canonical_value(value)),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const fn slot(name: &'static str) -> Template {
        Template::Slot(SlotPath::new(name, &[]))
    }

    const fn member(name: &'static str, value: Template) -> TemplateMember {
        TemplateMember::new(MemberName::Fixed(name), value)
    }

    fn rendered(template: &Template, slots: &Value, absent: AbsentMember) -> Option<Value> {
        let scope = Scope {
            slots: slots.as_object()?,
            item: None,
        };

        template.render_in(scope, absent)
    }

    #[test]
    fn a_member_without_a_value_is_left_out_or_null_as_the_format_says() {
        const TEMPLATE: Template = Template::Object(ObjectTemplate::new(&[
            member("data", slot("payload")),
            member("meta", slot("meta")),
        ]));
        let slots = json!({ "payload": [1] });

        assert_eq!(
            rendered(&TEMPLATE, &slots, AbsentMember::Omitted),
            Some(json!({ "data": [1] }))
        );
        assert_eq!(
            rendered(&TEMPLATE, &slots, AbsentMember::Null),
            Some(json!({ "data": [1], "meta": null }))
        );
    }

    #[test]
    fn a_slot_filled_with_null_has_a_value() {
        const TEMPLATE: Template =
            Template::Object(ObjectTemplate::new(&[member("data", slot("payload"))]));

        assert_eq!(
            rendered(
                &TEMPLATE,
                &json!({ "payload": null }),
                AbsentMember::Omitted
            ),
            Some(json!({ "data": null }))
        );
    }

    #[test]
    fn an_object_left_with_no_member_has_no_value() {
        const TEMPLATE: Template = Template::Object(ObjectTemplate::new(&[
            member(
                "source",
                Template::Object(ObjectTemplate::new(&[member("pointer", slot("pointer"))])),
            ),
            member("code", slot("code")),
        ]));

        assert_eq!(
            rendered(&TEMPLATE, &json!({ "code": "x" }), AbsentMember::Omitted),
            Some(json!({ "code": "x" }))
        );
        assert_eq!(rendered(&TEMPLATE, &json!({}), AbsentMember::Omitted), None);
    }

    #[test]
    fn merged_members_win_over_those_of_the_format() {
        const TEMPLATE: Template = Template::Object(
            ObjectTemplate::new(&[
                member("code", slot("code")),
                member("status", slot("status")),
            ])
            .merging("params"),
        );
        let slots = json!({ "code": "a", "status": 409, "params": { "code": "b", "extra": 1 } });

        assert_eq!(
            rendered(&TEMPLATE, &slots, AbsentMember::Omitted),
            Some(json!({ "code": "b", "status": 409, "extra": 1 }))
        );
    }

    #[test]
    fn a_text_joins_scalars_and_has_no_value_without_one_of_them() {
        const TEMPLATE: Template = Template::Text(&[
            TextPart::Fixed("/tasks/"),
            TextPart::Slot(SlotPath::new("task", &["id"])),
            TextPart::Fixed("?late="),
            TextPart::Slot(SlotPath::new("late", &[])),
        ]);

        assert_eq!(
            rendered(
                &TEMPLATE,
                &json!({ "task": { "id": 7 }, "late": true }),
                AbsentMember::Omitted
            ),
            Some(json!("/tasks/7?late=true"))
        );

        for slots in [
            json!({ "task": {}, "late": true }),
            json!({ "task": { "id": null }, "late": true }),
            json!({ "task": { "id": [7] }, "late": true }),
        ] {
            assert_eq!(
                rendered(&TEMPLATE, &slots, AbsentMember::Omitted),
                None,
                "slots {slots}"
            );
        }
    }

    #[test]
    fn each_element_is_read_through_the_item_slot() {
        const TEMPLATE: Template = Template::Each(EachTemplate::new(
            "issues",
            &Template::Object(ObjectTemplate::new(&[
                TemplateMember::new(
                    MemberName::Slot(SlotPath::new("item", &["in"])),
                    Template::Slot(SlotPath::new("item", &["pointer"])),
                ),
                member("status", slot("status")),
            ])),
        ));
        let slots = json!({
            "status": 400,
            "issues": [{ "in": "body", "pointer": "/a" }, { "in": "query", "pointer": "/b" }]
        });

        assert_eq!(
            rendered(&TEMPLATE, &slots, AbsentMember::Omitted),
            Some(json!([
                { "body": "/a", "status": 400 },
                { "query": "/b", "status": 400 }
            ]))
        );
        assert_eq!(
            rendered(
                &TEMPLATE,
                &json!({ "issues": "text" }),
                AbsentMember::Omitted
            ),
            None
        );
    }

    #[test]
    fn a_group_gathers_the_elements_of_one_key_and_drops_those_without_one() {
        const TEMPLATE: Template = Template::Group(GroupTemplate::new(
            "issues",
            &[TextPart::Slot(SlotPath::new("item", &["pointer"]))],
            &Template::Slot(SlotPath::new("item", &["rule"])),
        ));
        let slots = json!({ "issues": [
            { "pointer": "/title", "rule": "minLength" },
            { "rule": "lost" },
            { "pointer": "/title", "rule": "pattern" },
            { "pointer": "/0", "rule": "type" }
        ] });

        assert_eq!(
            rendered(&TEMPLATE, &slots, AbsentMember::Omitted),
            Some(json!({ "/title": ["minLength", "pattern"], "/0": ["type"] }))
        );
        assert_eq!(
            rendered(&TEMPLATE, &json!({ "issues": [] }), AbsentMember::Omitted),
            Some(json!({}))
        );
    }

    #[test]
    fn arrays_and_literals_write_what_the_format_fixes() {
        const TEMPLATE: Template = Template::Array(&[
            Template::Literal(Literal::Text("v1")),
            Template::Literal(Literal::Null),
            Template::Literal(Literal::Boolean(false)),
            Template::Literal(Literal::Integer(-3)),
            Template::Literal(Literal::Number(0.5)),
            slot("absent"),
        ]);

        assert_eq!(
            rendered(&TEMPLATE, &json!({}), AbsentMember::Null),
            Some(json!(["v1", null, false, -3, 0.5]))
        );
    }
}
