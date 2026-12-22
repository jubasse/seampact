//! Reads a value back into the slots of the template that wrote it.
//!
//! A slot reads whatever stands where it is written, and must read the same value wherever it is
//! written. What does not match is returned as failures, each named by its pointer.

use std::collections::BTreeMap;

use seampact_ir::{EachTemplate, MemberName, ObjectTemplate, Template, TextPart};
use seampact_json::{JsonObject, JsonValue, js_text_of, stringify_json};

use crate::readable_template::literal_name_of;
use crate::strict_equality::is_deep_strict_equal;

pub(crate) const PAYLOAD_SLOT: &str = "payload";
pub(crate) const ITEMS_SLOT: &str = "items";
pub(crate) const ITEM_SLOT: &str = "item";

/// The slots a record is written as when its id stands apart from its other members.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RecordSlots {
    pub(crate) id: &'static str,
    pub(crate) fields: &'static str,
}

pub(crate) const ITEM_RECORD_SLOTS: RecordSlots = RecordSlots {
    id: "id",
    fields: "fields",
};
pub(crate) const ELEMENT_RECORD_SLOTS: RecordSlots = RecordSlots {
    id: "itemId",
    fields: "itemFields",
};

/// Whether a member of a template may be missing from a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemberPresence {
    /// Only a plain slot that is not the data may be missing (a last page has no `next`).
    Required,
    /// Any member may be missing, as in an error body.
    Optional,
}

/// Whether a slot has a value or a text; a value written alone beats the text a text template
/// gave it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Bindings<'ir> {
    values: BTreeMap<&'ir str, JsonValue>,
    texts: BTreeMap<&'ir str, String>,
    /// The record's id member, to rebuild a record a format writes as its id and fields.
    id_property: Option<&'ir str>,
}

impl<'ir> Bindings<'ir> {
    pub(crate) fn with_id_property(id_property: Option<&'ir str>) -> Self {
        Self {
            id_property,
            ..Self::default()
        }
    }

    pub(crate) fn value(&self, slot: &str) -> Option<&JsonValue> {
        self.values.get(slot)
    }

    /// The value of `slot`, or the record its id and fields slots make; a `null` value counts
    /// as none, as `??` reads it.
    pub(crate) fn data(&self, slot: &str) -> Option<JsonValue> {
        self.non_null_value(slot)
            .cloned()
            .or_else(|| self.record(ITEM_RECORD_SLOTS))
    }

    fn non_null_value(&self, slot: &str) -> Option<&JsonValue> {
        self.values
            .get(slot)
            .filter(|value| **value != JsonValue::Null)
    }

    /// The members with the id put back first.
    fn record(&self, slots: RecordSlots) -> Option<JsonValue> {
        let id_property = self.id_property?;
        let JsonValue::Object(fields) = self.values.get(slots.fields)? else {
            return None;
        };

        let id = self
            .non_null_value(slots.id)
            .cloned()
            .or_else(|| self.texts.get(slots.id).cloned().map(JsonValue::String));
        let mut record = JsonObject::new();

        if let Some(id) = id {
            record.insert(id_property.to_owned(), id);
        }

        record.extend(
            fields
                .iter()
                .map(|(name, value)| (name.clone(), value.clone())),
        );

        Some(JsonValue::Object(record))
    }

    /// Reads `value` through `template`.
    pub(crate) fn invert(
        &mut self,
        template: &'ir Template,
        value: &JsonValue,
        pointer: &str,
        presence: MemberPresence,
    ) -> Vec<String> {
        match template {
            Template::Slot(slot) => self.invert_slot(slot.slot.as_str(), value, pointer),
            Template::Text(text) => self.invert_text(&text.parts, value, pointer),
            Template::Literal(literal) if is_deep_strict_equal(&literal.value, value) => Vec::new(),
            Template::Literal(literal) => vec![format!(
                "{}: expected {}, got {}",
                at(pointer),
                stringify_json(&literal.value),
                stringify_json(value)
            )],
            Template::Array(array) => self.invert_array(&array.items, value, pointer),
            Template::Each(each) => self.invert_each(each, value, pointer),
            Template::Object(object) => self.invert_object(object, value, pointer, presence),
            Template::Group(_) => vec![format!(
                "{}: a keyed $each only stands in an error role's params",
                at(pointer)
            )],
            Template::Unknown(_) => vec![format!("{}: unknown template", at(pointer))],
        }
    }

    fn invert_slot(&mut self, slot: &'ir str, value: &JsonValue, pointer: &str) -> Vec<String> {
        if slot == ITEMS_SLOT && value.as_items().is_none() {
            return vec![format!("{}: expected an array", at(pointer))];
        }

        if let Some(bound) = self.values.get(slot)
            && !is_deep_strict_equal(bound, value)
        {
            return vec![slot_conflict(slot, pointer, bound, value)];
        }

        if let Some(text) = self.texts.get(slot)
            && !text_agrees(text, value)
        {
            let earlier = JsonValue::text(text);

            return vec![slot_conflict(slot, pointer, &earlier, value)];
        }

        self.values.insert(slot, value.clone());

        Vec::new()
    }

    /// The constant parts match exactly; each slot part reads the text in its place.
    fn invert_text(
        &mut self,
        parts: &'ir [TextPart],
        value: &JsonValue,
        pointer: &str,
    ) -> Vec<String> {
        let JsonValue::String(text) = value else {
            return vec![format!(
                "{}: expected a text, got {}",
                at(pointer),
                stringify_json(value)
            )];
        };

        if parts
            .iter()
            .any(|part| matches!(part, TextPart::Unknown(_)))
        {
            return vec![format!("{}: unknown text template part", at(pointer))];
        }

        let mut captured = Vec::new();

        if !captures_of(parts, text, &mut captured) {
            return vec![format!(
                "{}: {} does not fit the text template '{}'",
                at(pointer),
                stringify_json(value),
                template_text_of(parts)
            )];
        }

        captured
            .into_iter()
            .filter_map(|(slot, taken)| self.bind_text(slot, taken, pointer))
            .collect()
    }

    fn bind_text(&mut self, slot: &'ir str, text: &str, pointer: &str) -> Option<String> {
        let later = JsonValue::text(text);

        if let Some(bound) = self.values.get(slot)
            && !text_agrees(text, bound)
        {
            return Some(slot_conflict(slot, pointer, bound, &later));
        }

        if let Some(earlier) = self.texts.get(slot)
            && earlier != text
        {
            let earlier = JsonValue::text(earlier);

            return Some(slot_conflict(slot, pointer, &earlier, &later));
        }

        self.texts.insert(slot, text.to_owned());

        None
    }

    fn invert_array(
        &mut self,
        items: &'ir [Template],
        value: &JsonValue,
        pointer: &str,
    ) -> Vec<String> {
        if *value == JsonValue::Null {
            return Vec::new();
        }

        let Some(values) = value
            .as_items()
            .filter(|values| values.len() == items.len())
        else {
            return vec![format!(
                "{}: expected an array of {}",
                at(pointer),
                items.len()
            )];
        };

        items
            .iter()
            .zip(values)
            .enumerate()
            .flat_map(|(index, (item, value))| {
                let item_pointer = format!("{pointer}/{index}");

                self.invert(item, value, &item_pointer, MemberPresence::Optional)
            })
            .collect()
    }

    /// Each element reads its own item slots, and checks the slots it shares with the page
    /// against the page's.
    fn invert_each(
        &mut self,
        template: &'ir EachTemplate,
        value: &JsonValue,
        pointer: &str,
    ) -> Vec<String> {
        if *value == JsonValue::Null {
            return Vec::new();
        }

        let Some(values) = value.as_items() else {
            return vec![format!("{}: expected an array", at(pointer))];
        };

        let mut elements = Vec::with_capacity(values.len());
        let mut failures = Vec::new();

        for (index, element) in values.iter().enumerate() {
            let mut element_bindings = self.clone();
            let element_pointer = format!("{pointer}/{index}");

            failures.extend(element_bindings.invert(
                &template.r#as,
                element,
                &element_pointer,
                MemberPresence::Optional,
            ));

            let read = element_bindings
                .non_null_value(ITEM_SLOT)
                .cloned()
                .or_else(|| element_bindings.record(ELEMENT_RECORD_SLOTS));

            elements.push(read.unwrap_or_else(|| element.clone()));
        }

        let elements = JsonValue::Array(elements);
        failures.extend(self.invert_slot(template.of.as_str(), &elements, pointer));

        failures
    }

    fn invert_object(
        &mut self,
        template: &'ir ObjectTemplate,
        value: &JsonValue,
        pointer: &str,
        presence: MemberPresence,
    ) -> Vec<String> {
        if *value == JsonValue::Null {
            return Vec::new();
        }

        let JsonValue::Object(object) = value else {
            return vec![format!("{}: expected an object", at(pointer))];
        };

        let unclaimed: Vec<&str> = object
            .keys()
            .map(String::as_str)
            .filter(|name| {
                template
                    .members
                    .iter()
                    .all(|member| literal_name_of(&member.name) != Some(name))
            })
            .collect();
        let mut failures = Vec::new();

        // The page-level slots are read before the elements that repeat them.
        let mut members: Vec<_> = template.members.iter().collect();
        members.sort_by_key(|member| holds_each(&member.value));

        for member in members {
            let name = match literal_name_of(&member.name) {
                Some(name) => Some(name),
                None => match self.slot_named_member(&member.name, &unclaimed, pointer) {
                    Ok(name) => name,
                    Err(refused) => {
                        failures.extend(refused);
                        continue;
                    }
                },
            };

            let Some((name, member_value)) =
                name.and_then(|name| object.get(name).map(|value| (name, value)))
            else {
                if presence == MemberPresence::Required && is_required_member(&member.value) {
                    let member_pointer = format!("{pointer}/{}", name.unwrap_or("*"));

                    failures.push(format!("{}: member is absent", at(&member_pointer)));
                }

                continue;
            };

            let member_pointer = format!("{pointer}/{name}");

            failures.extend(self.invert(
                &member.value,
                member_value,
                &member_pointer,
                MemberPresence::Optional,
            ));
        }

        if let Some(merge) = &template.merge {
            let merged = unclaimed
                .iter()
                .filter_map(|name| {
                    object
                        .get(name)
                        .map(|value| ((*name).to_owned(), value.clone()))
                })
                .collect();

            let merged = JsonValue::Object(merged);
            failures.extend(self.invert_slot(merge.as_str(), &merged, pointer));
        }

        failures
    }

    /// A member named by a slot (`$collection`) is the one unclaimed member, or the one the slot
    /// already names; the error holds what does not match.
    fn slot_named_member<'body>(
        &mut self,
        name: &'ir MemberName,
        candidates: &[&'body str],
        pointer: &str,
    ) -> Result<Option<&'body str>, Vec<String>> {
        let MemberName::Slot(name) = name else {
            return Err(vec![format!("{}: unknown member name", at(pointer))]);
        };

        let slot = name.slot.as_str();
        let bound = match self.non_null_value(slot) {
            Some(value) => value.as_text(),
            None => self.texts.get(slot).map(String::as_str),
        };
        let named = bound.and_then(|bound| candidates.iter().find(|name| **name == bound));

        if let Some(named) = named {
            return Ok(Some(named));
        }

        match candidates {
            [] => Ok(None),
            [only] => {
                let failures = self.invert_slot(slot, &JsonValue::text(only), pointer);

                if failures.is_empty() {
                    Ok(Some(only))
                } else {
                    Err(failures)
                }
            }
            _ => Err(vec![format!(
                "{}: the members {} could each be the one named by ${slot}",
                at(pointer),
                candidates.join(", ")
            )]),
        }
    }
}

/// Matches `text` against the parts, each slot part taking as little as it can.
fn captures_of<'ir, 'text>(
    parts: &'ir [TextPart],
    text: &'text str,
    captured: &mut Vec<(&'ir str, &'text str)>,
) -> bool {
    let Some((part, following)) = parts.split_first() else {
        return text.is_empty();
    };

    match part {
        TextPart::Text(constant) => text
            .strip_prefix(constant.text.as_str())
            .is_some_and(|rest| captures_of(following, rest, captured)),
        TextPart::Slot(slot) => {
            let ends = text.char_indices().map(|(end, _)| end).chain([text.len()]);

            for end in ends {
                let (taken, rest) = text.split_at(end);
                captured.push((slot.slot.as_str(), taken));

                if captures_of(following, rest, captured) {
                    return true;
                }

                captured.pop();
            }

            false
        }
        TextPart::Unknown(_) => false,
    }
}

fn template_text_of(parts: &[TextPart]) -> String {
    parts
        .iter()
        .map(|part| match part {
            TextPart::Text(constant) => constant.text.clone(),
            TextPart::Slot(slot) => format!("${{{}}}", slot.slot),
            TextPart::Unknown(unknown) => unknown.tag().to_owned(),
        })
        .collect()
}

fn text_agrees(text: &str, value: &JsonValue) -> bool {
    let is_scalar = matches!(
        value,
        JsonValue::String(_) | JsonValue::Number(_) | JsonValue::Bool(_)
    );

    is_scalar && js_text_of(Some(value)) == text
}

fn slot_conflict(slot: &str, pointer: &str, earlier: &JsonValue, later: &JsonValue) -> String {
    format!(
        "{}: the slot ${slot} reads {} here but {} elsewhere",
        at(pointer),
        stringify_json(later),
        stringify_json(earlier)
    )
}

fn holds_each(template: &Template) -> bool {
    match template {
        Template::Each(_) => true,
        Template::Object(object) => object
            .members
            .iter()
            .any(|member| holds_each(&member.value)),
        Template::Array(array) => array.items.iter().any(holds_each),
        Template::Slot(_)
        | Template::Text(_)
        | Template::Literal(_)
        | Template::Group(_)
        | Template::Unknown(_) => false,
    }
}

fn is_required_member(value: &Template) -> bool {
    let Template::Slot(slot) = value else {
        return true;
    };

    [ITEMS_SLOT, PAYLOAD_SLOT].contains(&slot.slot.as_str())
}

fn at(pointer: &str) -> &str {
    if pointer.is_empty() { "/" } else { pointer }
}
