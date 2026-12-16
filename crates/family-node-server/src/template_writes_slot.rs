//! Whether a template writes a slot.

use seampact_ir::{MemberName, Template, TextPart};

/// Whether `node` writes the slot `slot`, as a slot, in a text, in an item, in an `each` or in an
/// object member's name or value.
#[must_use]
pub fn template_writes_slot(node: &Template, slot: &str) -> bool {
    match node {
        Template::Slot(written) => written.slot.as_str() == slot,
        Template::Text(text) => text
            .parts
            .iter()
            .any(|part| matches!(part, TextPart::Slot(written) if written.slot.as_str() == slot)),
        Template::Array(array) => array
            .items
            .iter()
            .any(|item| template_writes_slot(item, slot)),
        Template::Each(each) => template_writes_slot(&each.r#as, slot),
        Template::Group(group) => {
            group.of.as_str() == slot || template_writes_slot(&group.r#as, slot)
        }
        Template::Object(object) => object.members.iter().any(|member| {
            matches!(&member.name, MemberName::Slot(written) if written.slot.as_str() == slot)
                || template_writes_slot(&member.value, slot)
        }),
        Template::Literal(_) | Template::Unknown(_) => false,
    }
}
