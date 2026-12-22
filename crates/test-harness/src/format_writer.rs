//! Writes a bare response as a wire format writes it, the inverse of the format reader.
//!
//! What is written is read back: a response the format cannot carry is refused.

use std::collections::BTreeSet;
use std::mem;

use seampact_ir::{Absent, HeaderTemplate, PagingStyle, Template, WireFormat};
use seampact_json::{JsonObject, JsonValue, js_text_of, stringify_json};

use crate::bare_response::{BareResponse, BareShape, WrittenResponse};
use crate::format_reader::{BARE_ERROR_SLOTS, PARAMS_SLOT, ReadFormat, read_error, read_payload};
use crate::harness_error::HarnessError;
use crate::readable_template::CODE_SLOT;
use crate::strict_equality::is_deep_strict_equal;
use crate::template_inversion::{ITEM_RECORD_SLOTS, ITEMS_SLOT, PAYLOAD_SLOT};
use crate::template_rendering::{
    AbsentMembers, ITEM_SELF_SLOT, SlotValues, TemplateRendering, record_slot_values,
};

/// The slot the meta members of a paging style are joined into.
const META_SLOT: &str = "meta";
const LINK_HEADER: &str = "Link";

/// The templates one response is written with.
#[derive(Debug, Clone, Copy)]
struct ResponseTemplates<'ir> {
    body: &'ir Template,
    headers: &'ir [HeaderTemplate],
    media: &'ir str,
    absent: AbsentMembers,
    /// The slot a success body reads back from, `None` for an error.
    data_slot: Option<&'static str>,
}

/// Writes responses in a format and, when the api pages, its paging style.
#[derive(Debug, Clone, Copy)]
pub struct FormatWriter<'ir> {
    format: ReadFormat<'ir>,
    paging: Option<&'ir PagingStyle>,
}

impl<'ir> FormatWriter<'ir> {
    /// The writer of `format` and, for its pages, of `paging`.
    ///
    /// # Errors
    ///
    /// A format has a template that cannot be inverted, so nothing it writes can be read back.
    pub fn try_new(
        format: &'ir WireFormat,
        paging: Option<&'ir PagingStyle>,
    ) -> Result<Self, HarnessError> {
        Ok(Self {
            format: ReadFormat::try_new(format, paging)?,
            paging,
        })
    }

    /// The body, media type and headers of `response`.
    ///
    /// # Errors
    ///
    /// The format cannot write the shape so that a reader gets the value back.
    pub fn write(&self, response: BareResponse<'_>) -> Result<WrittenResponse, HarnessError> {
        let written = match self.templates_of(response.shape) {
            Some(templates) => self.write_body(response, templates),
            None => write_empty(response),
        };

        written.map_err(|reason| HarnessError::UnwritableResponse {
            format_id: self.format.format.id.as_str().to_owned(),
            shape: response.shape,
            reason,
        })
    }

    /// `None` for a shape without a body.
    fn templates_of(&self, shape: BareShape) -> Option<ResponseTemplates<'ir>> {
        let format = self.format.format;
        let success = &format.success;
        let format_absent = absent_members_of(&format.absent);

        let (body, headers, data_slot) = match shape {
            BareShape::Item => (&success.item.body, &success.item.headers, PAYLOAD_SLOT),
            BareShape::Table => (&success.table.body, &success.table.headers, PAYLOAD_SLOT),
            BareShape::List => (&success.list.body, &success.list.headers, PAYLOAD_SLOT),
            BareShape::Page => (self.format.page_body, &success.page.headers, ITEMS_SLOT),
            BareShape::Error => {
                return Some(ResponseTemplates {
                    body: &format.error.body,
                    headers: &format.error.headers,
                    media: &format.error.media,
                    absent: format_absent,
                    data_slot: None,
                });
            }
            BareShape::Empty => return None,
        };

        let paging_absent = self
            .paging
            .filter(|_| shape == BareShape::Page)
            .map(|paging| absent_members_of(&paging.absent));

        Some(ResponseTemplates {
            body,
            headers,
            media: &format.media,
            absent: paging_absent.unwrap_or(format_absent),
            data_slot: Some(data_slot),
        })
    }

    fn write_body(
        &self,
        response: BareResponse<'_>,
        templates: ResponseTemplates<'ir>,
    ) -> Result<WrittenResponse, String> {
        let paging = self.paging.filter(|_| response.shape == BareShape::Page);
        let mut slots = slots_of(response)?;
        let item_selves = item_selves_of(response, &mut slots)?;
        let mut meta_slots = BTreeSet::new();

        if let Some(paging) = paging.filter(|paging| !paging.response.meta.is_empty()) {
            let mut rendering = TemplateRendering {
                slots: &slots,
                id_property: response.id_property,
                item_selves: &item_selves,
                written_slots: BTreeSet::new(),
            };
            let meta = rendered_meta(&mut rendering, paging, templates.absent)?;

            meta_slots = rendering.written_slots;
            join_meta(&mut slots, meta)?;
        }

        let mut rendering = TemplateRendering {
            slots: &slots,
            id_property: response.id_property,
            item_selves: &item_selves,
            written_slots: BTreeSet::new(),
        };
        let body = rendering
            .render(templates.body, templates.absent)?
            .ok_or("its templates write no body")?;

        // The facts of the paging meta count only when the body writes it.
        if rendering.written_slots.contains(META_SLOT) {
            rendering.written_slots.append(&mut meta_slots);
        }

        let mut headers = rendered_headers(&mut rendering, templates.headers)?;

        if let Some(paging) = paging {
            headers.extend(rendered_headers(&mut rendering, &paging.response.headers)?);
            headers.extend(link_header(&mut rendering, paging)?);
        }

        let written_slots = mem::take(&mut rendering.written_slots);
        let unread_members = self.read_back(response, templates, &body)?;
        let unwritten_facts = response
            .facts
            .keys()
            .filter(|name| !written_slots.contains(name.as_str()))
            .cloned()
            .collect();

        Ok(WrittenResponse {
            body: Some(body),
            media: Some(templates.media.to_owned()),
            headers,
            unread_members,
            unwritten_facts,
        })
    }

    /// The members of the value a reader does not get back from `body`.
    fn read_back(
        &self,
        response: BareResponse<'_>,
        templates: ResponseTemplates<'ir>,
        body: &JsonValue,
    ) -> Result<Vec<String>, String> {
        let Some(data_slot) = templates.data_slot else {
            return unread_error_members(
                self.format.format,
                templates.absent,
                response.value,
                body,
            );
        };

        let read = read_payload(templates.body, data_slot, response.id_property, body)
            .map_err(|why| format!("the body does not read back ({why})"))?;

        if !is_deep_strict_equal(&read, response.value) {
            return Err(format!("the body reads back as {}", stringify_json(&read)));
        }

        Ok(Vec::new())
    }
}

fn write_empty(response: BareResponse<'_>) -> Result<WrittenResponse, String> {
    if *response.value != JsonValue::Null {
        return Err("an empty response has no value".to_owned());
    }

    Ok(WrittenResponse {
        body: None,
        media: None,
        headers: Vec::new(),
        unread_members: Vec::new(),
        unwritten_facts: response.facts.keys().cloned().collect(),
    })
}

fn absent_members_of(absent: &Absent) -> AbsentMembers {
    if matches!(absent, Absent::Null) {
        AbsentMembers::Null
    } else {
        AbsentMembers::Omitted
    }
}

/// The facts, then the slots the value gives.
fn slots_of(response: BareResponse<'_>) -> Result<SlotValues, String> {
    let mut slots: SlotValues = response
        .facts
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();

    for (name, value) in value_slots_of(response)? {
        if slots.contains_key(&name) {
            return Err(format!("the fact '{name}' names a slot the value gives"));
        }

        slots.insert(name, value);
    }

    Ok(slots)
}

fn value_slots_of(response: BareResponse<'_>) -> Result<SlotValues, String> {
    let value = response.value;

    if response.shape == BareShape::Error {
        return error_slots_of(value);
    }

    if response.shape == BareShape::Page {
        if value.as_items().is_none() {
            return Err("the value of a page is the array of its items".to_owned());
        }

        return Ok(SlotValues::from([(ITEMS_SLOT.to_owned(), value.clone())]));
    }

    let mut slots = if response.shape == BareShape::Item {
        record_slot_values(value, response.id_property, ITEM_RECORD_SLOTS)
    } else {
        SlotValues::new()
    };

    slots.insert(PAYLOAD_SLOT.to_owned(), value.clone());

    Ok(slots)
}

/// The members of the error that have a slot, and `params` of the others.
fn error_slots_of(value: &JsonValue) -> Result<SlotValues, String> {
    let JsonValue::Object(members) = value else {
        return Err("the value of an error is an object".to_owned());
    };

    if !members.contains_key(CODE_SLOT) {
        return Err("an error has a code".to_owned());
    }

    let mut slots = SlotValues::new();
    let mut params = JsonObject::new();

    for (name, member) in members {
        if BARE_ERROR_SLOTS.contains(&name.as_str()) {
            slots.insert(name.clone(), member.clone());
        } else {
            params.insert(name.clone(), member.clone());
        }
    }

    if !params.is_empty() {
        slots.insert(PARAMS_SLOT.to_owned(), JsonValue::Object(params));
    }

    Ok(slots)
}

/// Takes the `itemSelf` fact of a page out of the slots: one URL for each item.
fn item_selves_of(
    response: BareResponse<'_>,
    slots: &mut SlotValues,
) -> Result<Vec<JsonValue>, String> {
    if response.shape != BareShape::Page {
        return Ok(Vec::new());
    }

    let items = response.value.as_items().map_or(0, <[JsonValue]>::len);

    match slots.remove(ITEM_SELF_SLOT) {
        None => Ok(Vec::new()),
        Some(JsonValue::Array(urls)) if urls.len() == items => Ok(urls),
        Some(_) => Err(format!(
            "the fact '{ITEM_SELF_SLOT}' is an array with one URL for each of the {items} items"
        )),
    }
}

/// The meta members of a paging style, none when no member has a value.
fn rendered_meta(
    rendering: &mut TemplateRendering<'_>,
    paging: &PagingStyle,
    absent: AbsentMembers,
) -> Result<JsonObject, String> {
    let mut meta = JsonObject::new();

    for member in &paging.response.meta {
        match rendering.render(&member.value, absent)? {
            Some(value) => {
                meta.insert(member.name.clone(), value);
            }
            None if absent == AbsentMembers::Null => {
                meta.insert(member.name.clone(), JsonValue::Null);
            }
            None => {}
        }
    }

    Ok(meta)
}

/// Adds the members of the `meta` fact to those of the paging style.
fn join_meta(slots: &mut SlotValues, paging_meta: JsonObject) -> Result<(), String> {
    let mut meta = paging_meta;

    match slots.remove(META_SLOT) {
        None => {}
        Some(JsonValue::Object(given)) => meta.extend(given),
        Some(_) => return Err(format!("the fact '{META_SLOT}' is an object")),
    }

    if !meta.is_empty() {
        slots.insert(META_SLOT.to_owned(), JsonValue::Object(meta));
    }

    Ok(())
}

/// The headers that have a value, as text.
fn rendered_headers(
    rendering: &mut TemplateRendering<'_>,
    templates: &[HeaderTemplate],
) -> Result<Vec<(String, String)>, String> {
    let mut headers = Vec::new();

    for header in templates {
        let text = match rendering.render(&header.value, AbsentMembers::Omitted)? {
            None | Some(JsonValue::Null) => continue,
            Some(JsonValue::String(text)) => text,
            Some(value @ (JsonValue::Bool(_) | JsonValue::Number(_))) => js_text_of(Some(&value)),
            Some(JsonValue::Array(_) | JsonValue::Object(_)) => {
                return Err(format!("the header '{}' is not a text value", header.name));
            }
        };

        headers.push((header.name.clone(), text));
    }

    Ok(headers)
}

/// The `Link` header of the page URLs the facts give.
fn link_header(
    rendering: &mut TemplateRendering<'_>,
    paging: &PagingStyle,
) -> Result<Option<(String, String)>, String> {
    let mut relations = Vec::new();

    for link in &paging.response.links {
        let role = link.role.as_str();

        match rendering.slots.get(role) {
            None | Some(JsonValue::Null) => {}
            Some(JsonValue::String(url)) => {
                relations.push(format!("<{url}>; rel=\"{}\"", link.rel));
                rendering.written_slots.insert(role.to_owned());
            }
            Some(_) => return Err(format!("the fact '{role}' is a URL")),
        }
    }

    Ok((!relations.is_empty()).then(|| (LINK_HEADER.to_owned(), relations.join(", "))))
}

/// The members of an error the reader does not get back, refusing one it reads otherwise.
fn unread_error_members(
    format: &WireFormat,
    absent: AbsentMembers,
    value: &JsonValue,
    body: &JsonValue,
) -> Result<Vec<String>, String> {
    let read = read_error(format, body);

    if !read.failures.is_empty() {
        return Err(format!(
            "the body does not read back ({})",
            read.failures.join(", ")
        ));
    }

    let (JsonValue::Object(given), JsonValue::Object(read)) = (value, &read.json) else {
        return Err("the body reads back as no error".to_owned());
    };

    for (name, read_value) in read {
        let is_written_absent = *read_value == JsonValue::Null && absent == AbsentMembers::Null;
        let agrees = given.get(name).map_or(is_written_absent, |value| {
            is_deep_strict_equal(value, read_value)
        });

        if !agrees {
            return Err(format!(
                "the body reads back '{name}' as {}",
                stringify_json(read_value)
            ));
        }
    }

    Ok(given
        .keys()
        .filter(|name| !read.contains_key(name))
        .cloned()
        .collect())
}
