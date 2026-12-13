//! The one reader of an option that takes `true` or `false`.

use seampact_json::{JsonObject, JsonValue};
use seampact_target::{IrLocation, Refusal};

/// The flag the option `key` writes in `options`, `default` when it writes none; a value that is
/// not a boolean is refused as `options.<key>.invalid` and reads as `default`.
///
/// `describe_value` writes the refused value into the message, as the target's language does.
pub fn read_flag_option(
    options: &JsonObject,
    key: &str,
    default: bool,
    describe_value: fn(&JsonValue) -> String,
    refusals: &mut Vec<Refusal>,
) -> bool {
    let Some(written) = options.get(key) else {
        return default;
    };

    if let JsonValue::Bool(flag) = written {
        return *flag;
    }

    refusals.push(
        Refusal::new(
            format!("options.{key}.invalid"),
            format!(
                "The option '{key}' is {}, not true or false.",
                describe_value(written)
            ),
            format!("Set '{key}' to true or false (the default is {default})."),
        )
        .with_member(IrLocation::root().below(&[key]).member),
    );

    default
}

#[cfg(test)]
mod tests {
    use seampact_json::stringify_json;

    use super::*;
    use crate::refusal_code;

    fn object_of(members: &[(&str, JsonValue)]) -> JsonObject {
        JsonObject::from_members(members.iter().cloned())
    }

    #[test]
    fn a_boolean_reads_as_itself_and_an_absent_key_as_the_default() {
        let mut refusals: Vec<Refusal> = Vec::new();
        let off = object_of(&[("strict", JsonValue::Bool(false))]);

        assert!(!read_flag_option(
            &off,
            "strict",
            true,
            stringify_json,
            &mut refusals
        ));
        assert!(read_flag_option(
            &object_of(&[]),
            "strict",
            true,
            stringify_json,
            &mut refusals
        ));
        assert_eq!(refusals, Vec::new());
    }

    #[test]
    fn the_code_is_the_one_the_shared_flag_options_list() {
        for (key, code) in [
            (
                "bodyValidation",
                refusal_code::OPTIONS_BODY_VALIDATION_INVALID,
            ),
            ("catchAll", refusal_code::OPTIONS_CATCH_ALL_INVALID),
        ] {
            let mut refusals = Vec::new();
            let word = object_of(&[(key, JsonValue::text("yes"))]);

            read_flag_option(&word, key, false, stringify_json, &mut refusals);

            assert_eq!(refusals[0].code, code, "key {key}");
        }
    }

    #[test]
    fn a_value_that_is_not_a_boolean_is_refused_and_reads_as_the_default() {
        let mut refusals = Vec::new();
        let word = object_of(&[("strict", JsonValue::text("yes"))]);

        assert!(!read_flag_option(
            &word,
            "strict",
            false,
            stringify_json,
            &mut refusals
        ));

        let [refusal] = refusals.as_slice() else {
            panic!("expected one refusal, got {refusals:?}");
        };

        assert_eq!(refusal.code, "options.strict.invalid");
        assert_eq!(refusal.member.as_deref(), Some("/strict"));
        assert_eq!(
            refusal.message,
            "The option 'strict' is \"yes\", not true or false."
        );
        assert_eq!(
            refusal.fix,
            "Set 'strict' to true or false (the default is false)."
        );
    }
}
