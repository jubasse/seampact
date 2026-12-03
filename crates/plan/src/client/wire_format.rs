//! The wire-format forms a client refuses: a format `$meta`, and an error body the client cannot
//! read back.

use seampact_ir::{MemberName, Template, WireFormat};
use seampact_target::{IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet};

const CODE_SLOT: &str = "code";
const PARAMS_MERGE: &str = "params";
const PROBLEM_MEDIA: [&str; 2] = ["application/problem+json", "application/json"];

/// The refusals of a wire format the client reads: no `$meta` yet, and errors are a JSON object
/// carrying the code with the code's params merged in. Success bodies and headers are read per
/// response, with the operation plan.
#[must_use]
pub fn refuse_format_forms(format: &WireFormat) -> Vec<Refusal> {
    let location = IrLocation::root().below(&["formats", format.id.as_str()]);
    let mut refusals: Vec<Refusal> = Vec::new();

    if !format.meta.is_empty() {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatMeta,
            "A format `$meta`",
            &location.below(&["meta"]),
        ));
    }

    refuse_error_shape(format, &location.below(&["error"]), &mut refusals);

    refusals
}

fn refuse_error_shape(format: &WireFormat, location: &IrLocation, refusals: &mut Vec<Refusal>) {
    let error = &format.error;

    if !PROBLEM_MEDIA.contains(&error.media.as_str()) {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatErrorMedia,
            &format!("A '{}' error body", error.media),
            &location.below(&["media"]),
        ));
    }

    if !error.headers.is_empty() {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatErrorHeaders,
            "An error header written by the format",
            &location.below(&["headers"]),
        ));
    }

    if !carries_code_with_merged_params(&error.body) {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatErrorBody,
            "An error body without a top-level `code` member and merged params",
            &location.below(&["body"]),
        ));
    }
}

fn is_whole_slot(template: &Template, slot: &str) -> bool {
    matches!(
        template,
        Template::Slot(slot_template)
            if slot_template.slot.as_str() == slot && slot_template.path.is_empty()
    )
}

fn carries_code_with_merged_params(body: &Template) -> bool {
    let Template::Object(object) = body else {
        return false;
    };
    let has_code = object.members.iter().any(|member| {
        matches!(&member.name, MemberName::Text(name) if name.text == CODE_SLOT)
            && is_whole_slot(&member.value, CODE_SLOT)
    });

    has_code
        && object
            .merge
            .as_ref()
            .is_some_and(|merge| merge.as_str() == PARAMS_MERGE)
}
