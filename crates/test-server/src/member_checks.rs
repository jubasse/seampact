//! The member forms a server case shares between its parts, each fault named by its JSON pointer.

use std::ops::RangeInclusive;

use seampact_json::{JsonReadError, JsonReadKind, JsonValue, js_integer_in_range};
use seampact_test_harness::{NamePattern, array_at, string_at};

pub(crate) const LOWERCASE_HEADER: NamePattern = NamePattern {
    source: "^[a-z0-9-]+$",
    matches: is_lowercase_header_name,
};

pub(crate) fn is_lowercase_header_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// A member that has the right JSON type and breaks a rule of the case format.
pub(crate) fn refusal(pointer: &str, reason: impl Into<String>) -> JsonReadError {
    JsonReadError {
        pointer: pointer.to_owned(),
        reason: reason.into(),
        kind: JsonReadKind::Invalid,
    }
}

/// The whole number of `range` at `pointer`, else refused with `reason`.
pub(crate) fn whole_number_at(
    value: Option<&JsonValue>,
    pointer: &str,
    range: RangeInclusive<i64>,
    reason: &str,
) -> Result<i64, JsonReadError> {
    let Some(JsonValue::Number(number)) = value else {
        return Err(refusal(pointer, reason));
    };

    js_integer_in_range(number, range).map_err(|_| refusal(pointer, reason))
}

/// The strings of the array at `pointer`, in order.
pub(crate) fn strings_at(
    value: Option<&JsonValue>,
    pointer: &str,
) -> Result<Vec<String>, JsonReadError> {
    array_at(value, pointer)?
        .iter()
        .enumerate()
        .map(|(index, item)| {
            string_at(Some(item), &format!("{pointer}/{index}")).map(str::to_owned)
        })
        .collect()
}
