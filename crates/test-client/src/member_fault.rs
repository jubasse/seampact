use seampact_json::{JsonReadError, JsonReadKind, JsonValue};

/// The refusal of the member at `pointer`.
pub(crate) fn member_fault(pointer: &str, reason: impl Into<String>) -> JsonReadError {
    JsonReadError {
        pointer: pointer.to_owned(),
        reason: reason.into(),
        kind: JsonReadKind::Invalid,
    }
}

/// The value of a member a case may leave out, or an error when it is `null`.
pub(crate) fn optional_member<'json>(
    value: Option<&'json JsonValue>,
    pointer: &str,
) -> Result<Option<&'json JsonValue>, JsonReadError> {
    match value {
        Some(JsonValue::Null) => Err(member_fault(pointer, "leave the member out, not null")),
        value => Ok(value),
    }
}
