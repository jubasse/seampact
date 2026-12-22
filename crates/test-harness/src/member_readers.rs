//! Reads a parsed JSON document member by member, each fault named by its JSON pointer.
//!
//! A value is an `Option` so a missing member is refused as the kind it should have been.

use seampact_json::{JsonObject, JsonReadError, JsonReadKind, JsonValue};

/// The lowest and highest HTTP status.
const STATUS_RANGE: (f64, f64) = (100.0, 599.0);

/// A form a name must have, with the regular expression a message shows for it.
#[derive(Debug, Clone, Copy)]
pub struct NamePattern {
    /// The regular expression `matches` implements.
    pub source: &'static str,
    /// Whether a text has the form.
    pub matches: fn(&str) -> bool,
}

pub(crate) fn fault(pointer: &str, reason: String) -> JsonReadError {
    JsonReadError {
        pointer: pointer.to_owned(),
        reason,
        kind: JsonReadKind::Invalid,
    }
}

/// The object at `pointer`; with `allowed_members`, any other member is refused by name.
///
/// # Errors
///
/// The value is no object, or holds a member outside `allowed_members`.
pub fn object_at<'json>(
    value: Option<&'json JsonValue>,
    pointer: &str,
    allowed_members: Option<&[&str]>,
) -> Result<&'json JsonObject, JsonReadError> {
    let Some(JsonValue::Object(object)) = value else {
        return Err(fault(pointer, "expected a JSON object".to_owned()));
    };

    let Some(allowed) = allowed_members else {
        return Ok(object);
    };

    if let Some(unknown) = object.keys().find(|name| !allowed.contains(&name.as_str())) {
        return Err(JsonReadError {
            pointer: format!("{pointer}/{unknown}"),
            reason: format!("unknown member; use one of {}", allowed.join(", ")),
            kind: JsonReadKind::UnknownMember,
        });
    }

    Ok(object)
}

/// The array at `pointer`.
///
/// # Errors
///
/// The value is no array.
pub fn array_at<'json>(
    value: Option<&'json JsonValue>,
    pointer: &str,
) -> Result<&'json [JsonValue], JsonReadError> {
    value
        .and_then(JsonValue::as_items)
        .ok_or_else(|| fault(pointer, "expected a JSON array".to_owned()))
}

/// The string at `pointer`.
///
/// # Errors
///
/// The value is no string.
pub fn string_at<'json>(
    value: Option<&'json JsonValue>,
    pointer: &str,
) -> Result<&'json str, JsonReadError> {
    value
        .and_then(JsonValue::as_text)
        .ok_or_else(|| fault(pointer, "expected a string".to_owned()))
}

/// The string at `pointer`, which has the form of `pattern`.
///
/// # Errors
///
/// The value is no string, or has another form.
pub fn matching_at<'json>(
    value: Option<&'json JsonValue>,
    pointer: &str,
    pattern: NamePattern,
) -> Result<&'json str, JsonReadError> {
    let text = string_at(value, pointer)?;

    if !(pattern.matches)(text) {
        let reason = format!("'{text}' does not match {}", pattern.source);

        return Err(fault(pointer, reason));
    }

    Ok(text)
}

/// The object of strings at `pointer`, in its member order.
///
/// # Errors
///
/// The value is no object, or a member is no string.
pub fn string_map_at(
    value: Option<&JsonValue>,
    pointer: &str,
) -> Result<Vec<(String, String)>, JsonReadError> {
    object_at(value, pointer, None)?
        .iter()
        .map(|(name, item)| {
            let text = string_at(Some(item), &format!("{pointer}/{name}"))?;

            Ok((name.clone(), text.to_owned()))
        })
        .collect()
}

/// The HTTP status at `pointer`: an integer from 100 to 599.
///
/// # Errors
///
/// The value is no such integer.
pub fn status_at(value: Option<&JsonValue>, pointer: &str) -> Result<u16, JsonReadError> {
    let refused = || {
        let reason = "the status is an integer from 100 to 599".to_owned();

        fault(pointer, reason)
    };

    let Some(JsonValue::Number(number)) = value else {
        return Err(refused());
    };

    let status = number.to_f64();
    let (lowest, highest) = STATUS_RANGE;

    if !number.is_integer() || status < lowest || status > highest {
        return Err(refused());
    }

    format!("{status}").parse().map_err(|_| refused())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> JsonValue {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_status_is_a_whole_number_from_100_to_599() {
        for (text, expected) in [("100", Some(100)), ("599", Some(599)), ("2.0e2", Some(200))] {
            let status = status_at(Some(&value(text)), "/status").ok();

            assert_eq!(status, expected, "input {text}");
        }

        for text in ["99", "600", "200.5", "\"200\""] {
            let error = status_at(Some(&value(text)), "/status").unwrap_err();

            assert_eq!(error.pointer, "/status", "input {text}");
        }
    }

    #[test]
    fn a_string_map_names_the_member_that_is_no_string() {
        let headers = value(r#"{"a":"1","b":2}"#);
        let error = string_map_at(Some(&headers), "/headers").unwrap_err();

        assert_eq!(error.to_string(), "expected a string at '/headers/b'");
    }
}
