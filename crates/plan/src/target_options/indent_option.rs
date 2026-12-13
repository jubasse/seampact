//! The one reader of the `indent` option of a target that prints with spaces.

use seampact_json::{JsonObject, JsonValue, js_integer_in_range, stringify_json};
use seampact_target::{IrLocation, Refusal};

const INDENT_KEY: &str = "indent";
const MAX_INDENT_SPACES: i64 = 8;

/// The number of spaces the `indent` option writes in `options`, `default_spaces` when it writes
/// none; a value that is not a whole number from 1 to 8 is refused with `invalid_code` and reads
/// as `default_spaces`.
pub fn read_indent_option(
    options: &JsonObject,
    default_spaces: usize,
    invalid_code: &str,
    refusals: &mut Vec<Refusal>,
) -> usize {
    let Some(written) = options.get(INDENT_KEY) else {
        return default_spaces;
    };

    if let Some(spaces) = indent_spaces_of(written) {
        return spaces;
    }

    refusals.push(
        Refusal::new(
            invalid_code,
            format!(
                "The option 'indent' is {}, not a number of spaces from 1 to {MAX_INDENT_SPACES}.",
                stringify_json(written)
            ),
            format!(
                "Set 'indent' to a whole number of spaces, or leave it out for {default_spaces}."
            ),
        )
        .with_member(IrLocation::root().below(&[INDENT_KEY]).member),
    );

    default_spaces
}

fn indent_spaces_of(written: &JsonValue) -> Option<usize> {
    let JsonValue::Number(number) = written else {
        return None;
    };

    js_integer_in_range(number, 1..=MAX_INDENT_SPACES)
        .ok()
        .and_then(|spaces| usize::try_from(spaces).ok())
}

#[cfg(test)]
mod tests {
    use seampact_json::JsonNumber;

    use super::*;

    const INVALID: &str = "options.indent.invalid";

    fn indent_of(written: JsonValue) -> JsonObject {
        JsonObject::from_members([("indent", written)])
    }

    fn whole(spaces: i64) -> JsonValue {
        JsonValue::Number(JsonNumber::from_i64(spaces))
    }

    #[test]
    fn a_whole_number_of_spaces_reads_as_itself_and_an_absent_key_as_the_default() {
        let mut refusals: Vec<Refusal> = Vec::new();

        assert_eq!(
            read_indent_option(&indent_of(whole(2)), 4, INVALID, &mut refusals),
            2
        );
        assert_eq!(
            read_indent_option(&JsonObject::default(), 4, INVALID, &mut refusals),
            4
        );
        assert_eq!(refusals, Vec::new());
    }

    #[test]
    fn a_number_outside_the_range_or_not_a_number_is_refused_and_reads_as_the_default() {
        for written in [whole(0), whole(9), JsonValue::text("2")] {
            let mut refusals = Vec::new();

            assert_eq!(
                read_indent_option(&indent_of(written.clone()), 4, INVALID, &mut refusals),
                4,
                "written {written:?}"
            );

            let [refusal] = refusals.as_slice() else {
                panic!("expected one refusal for {written:?}, got {refusals:?}");
            };

            assert_eq!(refusal.code, INVALID);
            assert_eq!(refusal.member.as_deref(), Some("/indent"));
            assert_eq!(
                refusal.fix,
                "Set 'indent' to a whole number of spaces, or leave it out for 4."
            );
        }
    }
}
