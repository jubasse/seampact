//! Go string literals and struct tags.

/// `text` as a Go string literal, on one line. A character that does not show, such as a change of the text's
/// direction, is written as its escape.
#[must_use]
pub fn string_literal(text: &str) -> String {
    let mut literal = String::from('"');

    for character in text.chars() {
        match character {
            '"' => literal.push_str("\\\""),
            '\\' => literal.push_str("\\\\"),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            '\'' => literal.push(character),
            // `escape_debug` changes only a character that does not show alone.
            _ if character.escape_debug().len() > 1 => {
                literal.push_str(&unicode_escape(character));
            }
            _ => literal.push(character),
        }
    }

    literal.push('"');

    literal
}

/// The escape of `character` by its code point.
pub(crate) fn unicode_escape(character: char) -> String {
    let code_point = u32::from(character);

    if u16::try_from(code_point).is_ok() {
        format!("\\u{code_point:04x}")
    } else {
        format!("\\U{code_point:08x}")
    }
}

/// The tag of a struct field, from each key (`json`) and its value.
#[must_use]
pub fn struct_tag(entries: &[(&str, &str)]) -> String {
    let pairs: Vec<String> = entries
        .iter()
        .map(|(key, value)| format!("{key}:{}", string_literal(value)))
        .collect();
    let tag = pairs.join(" ");

    // A raw literal has no escape for its own end.
    if tag.contains('`') {
        string_literal(&tag)
    } else {
        format!("`{tag}`")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_escapes_what_ends_it_and_what_does_not_show() {
        assert_eq!(string_literal("a\"b\\c'd`"), r#""a\"b\\c'd`""#);
        assert_eq!(
            string_literal("é\n\r\t\0\u{202e}\u{feff}\u{e0001}😀"),
            r#""é\n\r\t\u0000\u202e\ufeff\U000e0001😀""#
        );
    }

    #[test]
    fn a_tag_with_a_backtick_is_not_a_raw_literal() {
        assert_eq!(
            struct_tag(&[("json", "id,omitzero"), ("xml", "id")]),
            r#"`json:"id,omitzero" xml:"id"`"#
        );
        assert_eq!(struct_tag(&[("json", "a`b")]), r#""json:\"a`b\"""#);
    }
}
