//! A text as a TypeScript string literal.

use seampact_json::write_json_string;

/// `text` as a quoted TypeScript string literal: its JSON string text, which is a valid
/// JavaScript string literal whatever the text holds.
#[must_use]
pub fn string_literal(text: &str) -> String {
    let mut literal = String::new();

    write_json_string(&mut literal, text);

    literal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_and_escapes_as_json_stringify_does() {
        assert_eq!(string_literal("api.not_found"), r#""api.not_found""#);
        assert_eq!(string_literal("a\"b\\c\n"), r#""a\"b\\c\n""#);
    }
}
