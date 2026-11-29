//! A module specifier as a JavaScript string literal.

use seampact_json::write_json_string;

/// `specifier` as a quoted string literal of an `import` or `export` line: its JSON string text,
/// which is a valid JavaScript string literal whatever the specifier holds.
#[must_use]
pub fn module_specifier_literal(specifier: &str) -> String {
    let mut literal = String::new();

    write_json_string(&mut literal, specifier);

    literal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_a_plain_specifier_as_written() {
        assert_eq!(module_specifier_literal("./types.js"), r#""./types.js""#);
        assert_eq!(
            module_specifier_literal("@acme/api/client.js"),
            r#""@acme/api/client.js""#
        );
    }

    #[test]
    fn escapes_quotes_backslashes_and_control_characters() {
        assert_eq!(
            module_specifier_literal("../out \"v2\"\\x\n\t\u{1}/types"),
            r#""../out \"v2\"\\x\n\t\u0001/types""#
        );
    }

    #[test]
    fn keeps_every_other_character_as_itself() {
        assert_eq!(
            module_specifier_literal("./clés/\u{2028}types"),
            "\"./clés/\u{2028}types\""
        );
    }
}
