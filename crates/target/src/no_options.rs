//! The options of a target that takes none yet.

use seampact_json::{JsonObject, JsonValue};
use serde::Deserialize;

use crate::{IrLocation, Refusal, Refused, refusal_code};

/// The options of a target that takes none: naming and style options wait.
///
/// [`parse_no_options`] accepts `{}` or no options, and refuses every key by name. Reading it with
/// `parse_options::<NoOptions>` stops at the first key instead.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoOptions {}

/// Reads the raw `options` of a target that takes none; absent options read as `{}`.
///
/// # Errors
///
/// `options.invalid` at the root for options that are not an object, and one `options.unknown`
/// at `/<key>` for each key, in the order JavaScript lists them.
pub fn parse_no_options(raw: Option<&JsonValue>) -> Result<NoOptions, Refused> {
    let members = parse_option_object(raw)?;

    if members.is_empty() {
        return Ok(NoOptions {});
    }

    Err(Refused(
        members
            .keys()
            .map(|key| unknown_option_refusal(key))
            .collect(),
    ))
}

/// Reads the raw `options` as an object whose keys the target reads itself; absent options read
/// as `{}`.
///
/// # Errors
///
/// `options.invalid` at the root for options that are not an object.
pub fn parse_option_object(raw: Option<&JsonValue>) -> Result<JsonObject, Refused> {
    match raw {
        None => Ok(JsonObject::default()),
        Some(JsonValue::Object(members)) => Ok(members.clone()),
        Some(other) => Err(Refused(vec![not_an_object_refusal(other)])),
    }
}

/// The refusal of one key of a target that takes no option.
pub(crate) fn unknown_option_refusal(key: &str) -> Refusal {
    Refusal::new(
        refusal_code::OPTIONS_UNKNOWN,
        format!("The option '{key}' is not one this target knows; it takes no option yet."),
        format!("Remove '{key}' from the target's `options`."),
    )
    .with_member(IrLocation::root().below(&[key]).member)
}

fn not_an_object_refusal(raw: &JsonValue) -> Refusal {
    Refusal::new(
        refusal_code::OPTIONS_INVALID,
        format!("The target options are {}, not an object.", value_kind(raw)),
        "Write the target's `options` as an object, or leave it out.",
    )
    .with_member("")
}

// The words of JavaScript's `typeof`, with `null` and arrays named as the TypeScript names them.
fn value_kind(raw: &JsonValue) -> &'static str {
    match raw {
        JsonValue::Null => "null",
        JsonValue::Array(_) => "an array",
        JsonValue::Bool(_) => "a boolean",
        JsonValue::Number(_) => "a number",
        JsonValue::String(_) => "a string",
        JsonValue::Object(_) => "an object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(text: &str) -> JsonValue {
        let value: serde_json::Value = serde_json::from_str(text).unwrap();

        JsonValue::try_from(value).unwrap()
    }

    fn refusals_of(raw: &str) -> Vec<Refusal> {
        parse_no_options(Some(&options(raw))).unwrap_err().0
    }

    #[test]
    fn no_options_and_an_empty_object_are_accepted() {
        assert_eq!(parse_no_options(None), Ok(NoOptions {}));
        assert_eq!(parse_no_options(Some(&options("{}"))), Ok(NoOptions {}));
    }

    #[test]
    fn every_key_is_refused_by_name_in_javascript_key_order() {
        let refusals = refusals_of(r#"{"b": 2, "a": 1, "1": 0}"#);
        let members: Vec<_> = refusals
            .iter()
            .map(|refusal| refusal.member.as_deref())
            .collect();

        assert_eq!(members, [Some("/1"), Some("/b"), Some("/a")]);
        assert!(
            refusals
                .iter()
                .all(|refusal| refusal.code == refusal_code::OPTIONS_UNKNOWN)
        );
        assert_eq!(
            refusals[1].message,
            "The option 'b' is not one this target knows; it takes no option yet."
        );
        assert_eq!(refusals[1].fix, "Remove 'b' from the target's `options`.");
    }

    #[test]
    fn a_key_is_escaped_in_its_member_pointer() {
        let refusals = refusals_of(r#"{"a/b": 1}"#);

        assert_eq!(refusals[0].member.as_deref(), Some("/a~1b"));
    }

    #[test]
    fn options_that_are_no_object_are_refused_at_the_root_by_kind() {
        for (raw, kind) in [
            ("null", "null"),
            ("[1]", "an array"),
            ("true", "a boolean"),
            ("3", "a number"),
            (r#""x""#, "a string"),
        ] {
            let refusals = refusals_of(raw);

            assert_eq!(refusals.len(), 1);
            assert_eq!(refusals[0].code, refusal_code::OPTIONS_INVALID);
            assert_eq!(refusals[0].member.as_deref(), Some(""));
            assert_eq!(
                refusals[0].message,
                format!("The target options are {kind}, not an object.")
            );
        }
    }
}
