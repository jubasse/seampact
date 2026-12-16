//! The slots a template writes, and where one sits in the object a template renders.

use seampact_ir::{MemberName, Template};

/// The slots `node` writes, in its order, one entry per use; a `text` template and a member's
/// computed name write none.
#[must_use]
pub fn template_slots(node: &Template) -> Vec<&str> {
    match node {
        Template::Slot(slot) => vec![slot.slot.as_str()],
        Template::Each(each) => {
            let mut slots = vec![each.of.as_str()];

            slots.extend(template_slots(&each.r#as));

            slots
        }
        Template::Group(group) => {
            let mut slots = vec![group.of.as_str()];

            slots.extend(template_slots(&group.r#as));

            slots
        }
        Template::Object(object) => object
            .members
            .iter()
            .flat_map(|member| template_slots(&member.value))
            .collect(),
        Template::Array(array) => array.items.iter().flat_map(template_slots).collect(),
        Template::Text(_) | Template::Literal(_) | Template::Unknown(_) => Vec::new(),
    }
}

/// The member names, outermost first, that lead from the object `node` renders to the bare slot
/// `slot`; empty when `node` is that slot itself, `None` when it does not write the slot bare
/// under named members.
#[must_use]
pub fn slot_path(node: &Template, slot: &str) -> Option<Vec<String>> {
    match node {
        Template::Slot(slot_template) => {
            (slot_template.slot.as_str() == slot && slot_template.path.is_empty()).then(Vec::new)
        }
        Template::Object(object) => object.members.iter().find_map(|member| {
            let MemberName::Text(name) = &member.name else {
                return None;
            };
            let mut path = vec![name.text.clone()];

            path.extend(slot_path(&member.value, slot)?);

            Some(path)
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn template(value: serde_json::Value) -> Template {
        serde_json::from_value(value).unwrap()
    }

    fn slot(name: &str) -> serde_json::Value {
        json!({ "kind": "slot", "slot": name, "path": [] })
    }

    fn member(name: &str, value: serde_json::Value) -> serde_json::Value {
        let mut member = json!({ "name": { "kind": "text", "text": name } });

        member["value"] = value;

        member
    }

    #[test]
    fn lists_every_use_of_a_slot_in_template_order() {
        let node = template(json!({
            "kind": "object",
            "members": [
                member("data", json!({ "kind": "each", "of": "items", "as": slot("item") })),
                member("again", slot("items")),
                member("pair", json!({ "kind": "array", "items": [slot("page"), slot("limit")] })),
                member("fixed", json!({ "kind": "literal", "value": "x" })),
                member("text", json!({ "kind": "text", "parts": [{ "kind": "slot", "slot": "more", "path": [] }] })),
            ],
        }));

        assert_eq!(
            template_slots(&node),
            ["items", "item", "items", "page", "limit"]
        );
    }

    #[test]
    fn a_template_of_an_unknown_kind_writes_no_slot() {
        let node = template(json!({ "kind": "later", "slot": "items" }));

        assert_eq!(template_slots(&node), Vec::<&str>::new());
    }

    #[test]
    fn the_path_of_a_slot_is_the_named_members_above_it() {
        let node = template(json!({
            "kind": "object",
            "members": [
                member("meta", json!({ "kind": "object", "members": [member("total", slot("total"))] })),
                member("data", json!({ "kind": "object", "members": [member("rows", slot("items"))] })),
            ],
        }));

        assert_eq!(
            slot_path(&node, "items"),
            Some(vec!["data".to_owned(), "rows".to_owned()])
        );
        assert_eq!(
            slot_path(&node, "total"),
            Some(vec!["meta".to_owned(), "total".to_owned()])
        );
        assert_eq!(slot_path(&node, "payload"), None);
    }

    #[test]
    fn the_bare_slot_has_an_empty_path_and_a_slot_with_a_path_is_not_the_slot() {
        assert_eq!(
            slot_path(&template(slot("items")), "items"),
            Some(Vec::new())
        );
        assert_eq!(
            slot_path(
                &template(json!({ "kind": "slot", "slot": "payload", "path": ["id"] })),
                "payload"
            ),
            None
        );
    }

    #[test]
    fn a_computed_member_name_and_a_list_hide_the_slot() {
        let computed = template(json!({
            "kind": "object",
            "members": [{ "name": { "kind": "slot", "slot": "key" }, "value": slot("items") }],
        }));
        let listed = template(json!({ "kind": "array", "items": [slot("items")] }));

        assert_eq!(slot_path(&computed, "items"), None);
        assert_eq!(slot_path(&listed, "items"), None);
    }
}
