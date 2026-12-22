//! Writes a value through a wire template, as the server runtimes render it.

use std::collections::{BTreeMap, BTreeSet};

use seampact_ir::{MemberName, ObjectTemplate, Slot, Template, TextPart};
use seampact_json::{JsonObject, JsonValue, js_text_of};

use crate::template_inversion::{ELEMENT_RECORD_SLOTS, ITEM_SLOT, ITEMS_SLOT, RecordSlots};

/// The slot of an item's own URL, given by the caller for each item of a page.
pub(crate) const ITEM_SELF_SLOT: &str = "itemSelf";

/// The values of the slots, by name.
pub(crate) type SlotValues = BTreeMap<String, JsonValue>;

/// How a member without a value is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AbsentMembers {
    /// Left out.
    Omitted,
    /// Written `null`.
    Null,
}

/// Renders the templates of one response, and remembers the slots it wrote.
#[derive(Debug)]
pub(crate) struct TemplateRendering<'run> {
    pub(crate) slots: &'run SlotValues,
    /// The record's id member, to write an item as its id and fields.
    pub(crate) id_property: Option<&'run str>,
    /// The URL of each item of the page, empty when the caller gave none.
    pub(crate) item_selves: &'run [JsonValue],
    pub(crate) written_slots: BTreeSet<String>,
}

impl TemplateRendering<'_> {
    /// The value `template` writes, `None` when it writes none.
    ///
    /// # Errors
    ///
    /// The template holds a kind that no response body is written with.
    pub(crate) fn render(
        &mut self,
        template: &Template,
        absent: AbsentMembers,
    ) -> Result<Option<JsonValue>, String> {
        self.render_in(template, absent, &SlotValues::new())
    }

    /// `element` holds the slots of the item an `$each` is writing, which hide the page's.
    fn render_in(
        &mut self,
        template: &Template,
        absent: AbsentMembers,
        element: &SlotValues,
    ) -> Result<Option<JsonValue>, String> {
        match template {
            Template::Slot(slot) => Ok(self.slot_value(&slot.slot, &slot.path, element)),
            Template::Text(text) => Ok(self.text(&text.parts, element)?.map(JsonValue::String)),
            Template::Literal(literal) => Ok(Some(literal.value.clone())),
            Template::Array(array) => {
                let mut items = Vec::with_capacity(array.items.len());

                for item in &array.items {
                    items.extend(self.render_in(item, absent, element)?);
                }

                Ok(Some(JsonValue::Array(items)))
            }
            Template::Each(each) => self.each(&each.of, &each.r#as, absent, element),
            Template::Object(object) => self.object(object, absent, element),
            Template::Group(_) => {
                Err("a keyed $each only stands in an error role's params".to_owned())
            }
            Template::Unknown(unknown) => Err(format!("unknown template kind '{}'", unknown.tag())),
        }
    }

    fn each(
        &mut self,
        of: &Slot,
        template: &Template,
        absent: AbsentMembers,
        element: &SlotValues,
    ) -> Result<Option<JsonValue>, String> {
        let Some(JsonValue::Array(source)) = self.slot_value(of, &[], element) else {
            return Ok(None);
        };

        let mut items = Vec::with_capacity(source.len());

        for (index, item) in source.iter().enumerate() {
            let bound = self.element_slots(of.as_str(), index, item);

            items.extend(self.render_in(template, absent, &bound)?);
        }

        Ok(Some(JsonValue::Array(items)))
    }

    fn element_slots(&self, of: &str, index: usize, item: &JsonValue) -> SlotValues {
        let mut bound = SlotValues::from([(ITEM_SLOT.to_owned(), item.clone())]);

        if of != ITEMS_SLOT {
            return bound;
        }

        bound.extend(record_slot_values(
            item,
            self.id_property,
            ELEMENT_RECORD_SLOTS,
        ));

        if let Some(url) = self.item_selves.get(index) {
            bound.insert(ITEM_SELF_SLOT.to_owned(), url.clone());
        }

        bound
    }

    fn object(
        &mut self,
        template: &ObjectTemplate,
        absent: AbsentMembers,
        element: &SlotValues,
    ) -> Result<Option<JsonValue>, String> {
        let mut object = JsonObject::new();

        for member in &template.members {
            let Some(name) = self.member_name(&member.name, element) else {
                continue;
            };

            match self.render_in(&member.value, absent, element)? {
                Some(value) => {
                    object.insert(name, value);
                }
                None if absent == AbsentMembers::Null => {
                    object.insert(name, JsonValue::Null);
                }
                None => {}
            }
        }

        if let Some(merge) = &template.merge
            && let Some(JsonValue::Object(merged)) = self.slot_value(merge, &[], element)
        {
            object.extend(merged);
        }

        Ok((!object.is_empty()).then_some(JsonValue::Object(object)))
    }

    fn member_name(&mut self, name: &MemberName, element: &SlotValues) -> Option<String> {
        match name {
            MemberName::Text(name) => Some(name.text.clone()),
            MemberName::Slot(name) => match self.slot_value(&name.slot, &[], element)? {
                JsonValue::String(text) => Some(text),
                number @ JsonValue::Number(_) => Some(js_text_of(Some(&number))),
                _ => None,
            },
            MemberName::Unknown(_) => None,
        }
    }

    /// The text of the parts, `None` when a slot of them has no scalar value.
    fn text(&mut self, parts: &[TextPart], element: &SlotValues) -> Result<Option<String>, String> {
        let mut text = String::new();

        for part in parts {
            match part {
                TextPart::Text(part) => text.push_str(&part.text),
                TextPart::Slot(part) => match self.slot_value(&part.slot, &part.path, element) {
                    None | Some(JsonValue::Null | JsonValue::Array(_) | JsonValue::Object(_)) => {
                        return Ok(None);
                    }
                    Some(value) => text.push_str(&js_text_of(Some(&value))),
                },
                TextPart::Unknown(_) => return Err("unknown text template part".to_owned()),
            }
        }

        Ok(Some(text))
    }

    fn slot_value(
        &mut self,
        slot: &Slot,
        path: &[String],
        element: &SlotValues,
    ) -> Option<JsonValue> {
        let name = slot.as_str();
        let mut value = element.get(name).or_else(|| self.slots.get(name))?;

        for member in path {
            let JsonValue::Object(object) = value else {
                return None;
            };

            value = object.get(member)?;
        }

        let value = value.clone();
        self.written_slots.insert(name.to_owned());

        Some(value)
    }
}

/// The id and fields slots of a record, none for a value that is no record of `id_property`.
pub(crate) fn record_slot_values(
    record: &JsonValue,
    id_property: Option<&str>,
    slots: RecordSlots,
) -> SlotValues {
    let (Some(id_property), JsonValue::Object(members)) = (id_property, record) else {
        return SlotValues::new();
    };

    let mut fields = members.clone();
    let id = fields.remove(id_property);
    let mut values = SlotValues::from([(slots.fields.to_owned(), JsonValue::Object(fields))]);

    if let Some(id) = id {
        values.insert(slots.id.to_owned(), id);
    }

    values
}
