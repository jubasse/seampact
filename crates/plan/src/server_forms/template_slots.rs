//! What a template writes, read from its JSON form as `KeptForms.php` reads it: the slots it
//! names, the member names down to one slot, and whether it renders a scalar.

use seampact_diagnostics::InternalError;
use seampact_ir::{Template, to_json_value};
use seampact_json::{JsonObject, JsonValue};
use seampact_target::TargetFailure;

/// The slot a success body writes the handler's payload through.
pub(super) const PAYLOAD_SLOT: &str = "payload";

/// The slot `each` binds to each item inside its `as`: the renderer fills it.
const EACH_ITEM_SLOT: &str = "item";

/// The page slots that hold an object or a list, which no header can carry.
const STRUCTURED_PAGE_SLOTS: [&str; 2] = ["items", "meta"];

const KIND_MEMBER: &str = "kind";
const SLOT_KIND: &str = "slot";
const SLOT_MEMBER: &str = "slot";
const PATH_MEMBER: &str = "path";
const TEXT_KIND: &str = "text";
const LITERAL_KIND: &str = "literal";
const OBJECT_KIND: &str = "object";
const EACH_KIND: &str = "each";

/// The JSON form of `template`, the one the slot readers walk.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the template does not encode: a bug of the IR types.
pub(super) fn template_json(template: &Template) -> Result<JsonValue, TargetFailure> {
    to_json_value(template).map_err(|error| {
        TargetFailure::Internal(InternalError::new(format!(
            "a template of the IR does not encode as JSON: {error}"
        )))
    })
}

/// The member names down to `slot`, reached through named object members only, or the slot's
/// `merge` into one of them; `None` when the template does not write it so.
pub(super) fn slot_path(template: &JsonValue, slot: &str) -> Option<Vec<String>> {
    let JsonValue::Object(object) = template else {
        return None;
    };

    let kind = object.text_member(KIND_MEMBER);

    if kind == Some(SLOT_KIND) {
        return slot_without_path(object, slot).then(Vec::new);
    }

    if kind != Some(OBJECT_KIND)
        || object
            .get("members")
            .is_none_or(|members| members.as_items().is_none())
    {
        return None;
    }

    if object.text_member("merge") == Some(slot) {
        return Some(Vec::new());
    }

    object
        .array_member("members")
        .iter()
        .find_map(|member| path_through_member(member, slot))
}

fn slot_without_path(template: &JsonObject, slot: &str) -> bool {
    let no_path =
        matches!(template.get(PATH_MEMBER), Some(JsonValue::Array(path)) if path.is_empty());

    template.text_member(SLOT_MEMBER) == Some(slot) && no_path
}

fn path_through_member(member: &JsonValue, slot: &str) -> Option<Vec<String>> {
    let JsonValue::Object(member) = member else {
        return None;
    };

    let JsonValue::Object(name) = member.get("name")? else {
        return None;
    };

    if name.text_member(KIND_MEMBER) != Some(TEXT_KIND) {
        return None;
    }

    let text = name.text_member("text")?;
    let rest = slot_path(member.get("value")?, slot)?;

    Some(std::iter::once(text.to_owned()).chain(rest).collect())
}

/// The slot names a template writes, at any depth, without the item each `each` binds.
pub(super) fn template_slots(template: &JsonValue) -> Vec<String> {
    match template {
        JsonValue::Array(items) => items.iter().flat_map(template_slots).collect(),
        JsonValue::Object(object) if object.text_member(KIND_MEMBER) == Some(EACH_KIND) => {
            each_slots(object)
        }
        JsonValue::Object(object) => object_slots(object),
        _ => Vec::new(),
    }
}

fn each_slots(each: &JsonObject) -> Vec<String> {
    let source = each.text_member("of").map(str::to_owned);
    let bound = each
        .get("as")
        .map(template_slots)
        .unwrap_or_default()
        .into_iter()
        .filter(|slot| slot != EACH_ITEM_SLOT);

    source.into_iter().chain(bound).collect()
}

fn object_slots(object: &JsonObject) -> Vec<String> {
    let own = (object.text_member(KIND_MEMBER) == Some(SLOT_KIND))
        .then(|| object.text_member(SLOT_MEMBER))
        .flatten()
        .map(str::to_owned);

    own.into_iter()
        .chain(object.values().flat_map(template_slots))
        .collect()
}

/// Whether a header written from the template has a text value: a template that renders an
/// object or an array has none.
pub(super) fn is_scalar_template(template: &JsonValue) -> bool {
    let JsonValue::Object(object) = template else {
        return false;
    };

    match object.text_member(KIND_MEMBER) {
        Some(TEXT_KIND) => true,
        Some(LITERAL_KIND) => !matches!(
            object.get("value"),
            Some(JsonValue::Array(_) | JsonValue::Object(_))
        ),
        Some(SLOT_KIND) => slot_is_scalar(object),
        _ => false,
    }
}

fn slot_is_scalar(slot: &JsonObject) -> bool {
    let has_path = match slot.get(PATH_MEMBER) {
        None => false,
        Some(JsonValue::Array(path)) => !path.is_empty(),
        Some(_) => true,
    };
    let structured = slot
        .text_member(SLOT_MEMBER)
        .is_some_and(|name| STRUCTURED_PAGE_SLOTS.contains(&name));

    has_path || !structured
}

#[cfg(test)]
mod tests {
    use seampact_json::JsonValue;

    use super::*;

    fn parsed(text: &str) -> Result<JsonValue, Box<dyn std::error::Error>> {
        Ok(JsonValue::try_from(serde_json::from_str::<
            serde_json::Value,
        >(text)?)?)
    }

    #[test]
    fn a_payload_slot_is_found_through_named_members_only() -> Result<(), Box<dyn std::error::Error>>
    {
        let template = parsed(
            r#"{"kind":"object","members":[
                {"name":{"kind":"text","text":"meta"},"value":{"kind":"text","parts":[]}},
                {"name":{"kind":"text","text":"data"},"value":{"kind":"slot","slot":"payload","path":[]}}
            ]}"#,
        )?;

        assert_eq!(
            slot_path(&template, "payload"),
            Some(vec!["data".to_owned()])
        );

        Ok(())
    }

    #[test]
    fn a_merged_payload_slot_has_an_empty_path() -> Result<(), Box<dyn std::error::Error>> {
        let template = parsed(r#"{"kind":"object","members":[],"merge":"payload"}"#)?;

        assert_eq!(slot_path(&template, "payload"), Some(Vec::new()));

        Ok(())
    }

    #[test]
    fn a_payload_slot_under_a_slot_named_member_or_a_path_is_not_found()
    -> Result<(), Box<dyn std::error::Error>> {
        let named_by_slot = parsed(
            r#"{"kind":"object","members":[
                {"name":{"kind":"slot","slot":"status"},"value":{"kind":"slot","slot":"payload","path":[]}}
            ]}"#,
        )?;
        let with_path = parsed(r#"{"kind":"slot","slot":"payload","path":["id"]}"#)?;

        assert_eq!(slot_path(&named_by_slot, "payload"), None);
        assert_eq!(slot_path(&with_path, "payload"), None);

        Ok(())
    }

    #[test]
    fn the_slots_of_a_template_leave_out_the_item_each_binds()
    -> Result<(), Box<dyn std::error::Error>> {
        let template = parsed(
            r#"{"kind":"object","members":[
                {"name":{"kind":"text","text":"items"},"value":{"kind":"each","of":"items","as":
                    {"kind":"object","members":[
                        {"name":{"kind":"text","text":"id"},"value":{"kind":"slot","slot":"item","path":["id"]}},
                        {"name":{"kind":"text","text":"href"},"value":{"kind":"slot","slot":"itemSelf","path":[]}}
                    ]}}},
                {"name":{"kind":"text","text":"label"},"value":{"kind":"text","parts":[
                    {"kind":"text","text":"x"},{"kind":"slot","slot":"total","path":[]}]}}
            ],"merge":"meta"}"#,
        )?;

        assert_eq!(template_slots(&template), ["items", "itemSelf", "total"]);

        Ok(())
    }

    #[test]
    fn a_scalar_template_is_text_a_scalar_literal_or_a_slot_that_is_not_structured()
    -> Result<(), Box<dyn std::error::Error>> {
        for (text, scalar) in [
            (r#"{"kind":"text","parts":[]}"#, true),
            (r#"{"kind":"literal","value":3}"#, true),
            (r#"{"kind":"literal","value":null}"#, true),
            (r#"{"kind":"literal","value":[1]}"#, false),
            (r#"{"kind":"literal","value":{"a":1}}"#, false),
            (r#"{"kind":"slot","slot":"total","path":[]}"#, true),
            (r#"{"kind":"slot","slot":"items","path":[]}"#, false),
            (r#"{"kind":"slot","slot":"items","path":["0"]}"#, true),
            (r#"{"kind":"object","members":[]}"#, false),
            (r#"{"kind":"array","items":[]}"#, false),
        ] {
            assert_eq!(
                is_scalar_template(&parsed(text)?),
                scalar,
                "template {text}"
            );
        }

        Ok(())
    }
}
