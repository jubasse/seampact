//! Refuses a wire template no reader can invert.

use seampact_ir::{MemberName, ObjectTemplate, Template, TextPart};

use crate::harness_error::HarnessError;

/// The slot that holds an error's code.
pub(crate) const CODE_SLOT: &str = "code";

/// Where a template stands, for the message that refuses it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TemplatePlace<'run> {
    pub(crate) format_id: &'run str,
    pub(crate) place: &'run str,
}

impl TemplatePlace<'_> {
    fn refused(self, reason: String) -> HarnessError {
        HarnessError::UnreadableTemplate {
            format_id: self.format_id.to_owned(),
            place: self.place.to_owned(),
            reason,
        }
    }
}

/// The text of a member name, `None` for one a slot gives.
pub(crate) fn literal_name_of(name: &MemberName) -> Option<&str> {
    match name {
        MemberName::Text(name) => Some(&name.text),
        MemberName::Slot(_) | MemberName::Unknown(_) => None,
    }
}

/// Refuses a slot written with a member path, a member named by a slot beside `$merge`, and a
/// kind this IR revision does not know.
///
/// # Errors
///
/// The template holds one of them.
pub(crate) fn refuse_uninvertible(
    template: &Template,
    place: TemplatePlace<'_>,
) -> Result<(), HarnessError> {
    match template {
        Template::Slot(slot) if !slot.path.is_empty() => Err(place.refused(format!(
            "the slot '${}.{}' cannot be read back",
            slot.slot,
            slot.path.join(".")
        ))),
        Template::Slot(_) | Template::Text(_) | Template::Literal(_) | Template::Group(_) => Ok(()),
        Template::Array(array) => array
            .items
            .iter()
            .try_for_each(|item| refuse_uninvertible(item, place)),
        Template::Each(each) => refuse_uninvertible(&each.r#as, place),
        Template::Object(object) => refuse_uninvertible_object(object, place),
        Template::Unknown(unknown) => {
            Err(place.refused(format!("unknown template kind '{}'", unknown.tag())))
        }
    }
}

fn refuse_uninvertible_object(
    template: &ObjectTemplate,
    place: TemplatePlace<'_>,
) -> Result<(), HarnessError> {
    let named_by_slot = template
        .members
        .iter()
        .any(|member| literal_name_of(&member.name).is_none());

    if let Some(merge) = template.merge.as_ref().filter(|_| named_by_slot) {
        return Err(place.refused(format!(
            "a member named by a slot beside '$merge: ${merge}' cannot be read back"
        )));
    }

    template
        .members
        .iter()
        .try_for_each(|member| refuse_uninvertible(&member.value, place))
}

/// Refuses an error body that writes its code only inside a text template, or not at all.
///
/// # Errors
///
/// The code cannot be read back from the body.
pub(crate) fn refuse_code_only_in_text(
    template: &Template,
    place: TemplatePlace<'_>,
) -> Result<(), HarnessError> {
    if writes_slot_alone(template, CODE_SLOT) || matches!(template, Template::Unknown(_)) {
        return Ok(());
    }

    let text_member = match template {
        Template::Object(object) => object
            .members
            .iter()
            .find(|member| text_mentions_slot(&member.value, CODE_SLOT)),
        _ => None,
    };

    Err(place.refused(
        match text_member.and_then(|member| literal_name_of(&member.name)) {
            Some(name) => format!(
                "the member '{name}' writes the code only inside a text template, which cannot be read back"
            ),
            None => "the body writes no '$code' member".to_owned(),
        },
    ))
}

fn writes_slot_alone(template: &Template, slot: &str) -> bool {
    match template {
        Template::Slot(written) => written.slot.as_str() == slot,
        Template::Object(object) => object
            .members
            .iter()
            .any(|member| writes_slot_alone(&member.value, slot)),
        Template::Array(array) => array.items.iter().any(|item| writes_slot_alone(item, slot)),
        Template::Each(each) => writes_slot_alone(&each.r#as, slot),
        Template::Text(_) | Template::Literal(_) | Template::Group(_) | Template::Unknown(_) => {
            false
        }
    }
}

fn text_mentions_slot(template: &Template, slot: &str) -> bool {
    match template {
        Template::Text(text) => text
            .parts
            .iter()
            .any(|part| matches!(part, TextPart::Slot(part) if part.slot.as_str() == slot)),
        Template::Object(object) => object
            .members
            .iter()
            .any(|member| text_mentions_slot(&member.value, slot)),
        Template::Slot(_)
        | Template::Literal(_)
        | Template::Array(_)
        | Template::Each(_)
        | Template::Group(_)
        | Template::Unknown(_) => false,
    }
}
