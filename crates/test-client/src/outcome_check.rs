use seampact_json::{JsonValue, stringify_json};

use crate::expected_outcome::{ExpectedOutcome, OutcomeKind};

/// The kind a driver posts for an operation the generated client has no method for.
const UNSUPPORTED: &str = "unsupported";

/// What the outcome a driver posted makes of its step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OutcomeVerdict {
    Expected,
    /// The client cannot make the call, so the run refuses the case.
    Unsupported(String),
    Mismatch(String),
}

pub(crate) fn judge_outcome(expected: &ExpectedOutcome, posted: &JsonValue) -> OutcomeVerdict {
    let kind = posted
        .as_object()
        .and_then(|members| members.get("kind"))
        .and_then(JsonValue::as_text);

    if kind == Some(UNSUPPORTED) {
        return OutcomeVerdict::Unsupported(stringify_json(posted));
    }

    // A failed call is compared by its kind: the reason is the client's own text.
    let is_expected = if expected.kind == OutcomeKind::Failed {
        is_failed_with_a_reason(posted)
    } else {
        *posted == expected.value
    };

    if is_expected {
        return OutcomeVerdict::Expected;
    }

    OutcomeVerdict::Mismatch(format!(
        "the outcome is {}, expected {}",
        stringify_json(posted),
        stringify_json(&expected.value)
    ))
}

fn is_failed_with_a_reason(posted: &JsonValue) -> bool {
    let Some(members) = posted.as_object() else {
        return false;
    };
    let text_of = |name| members.get(name).and_then(JsonValue::as_text);

    members.len() == 2
        && text_of("kind") == Some(OutcomeKind::Failed.as_str())
        && text_of("reason").is_some_and(|reason| !reason.is_empty())
}
