//! A string literal in a language's own quoting and escapes, as its 1.x printer writes it.

use std::fmt::Write as _;

use crate::language_rules::StringEscapes;

const SINGLE_QUOTE: char = '\'';
const DOUBLE_QUOTE: char = '"';
const BACKSLASH: char = '\\';
const FIRST_PRINTABLE_ASCII: u32 = 0x20;
const LAST_PRINTABLE_ASCII: u32 = 0x7E;
const LAST_BASIC_MULTILINGUAL_PLANE: u32 = 0xFFFF;
const ESCAPE_CHARACTER: char = '\u{1B}';

/// The literal of `text` under `escapes`.
///
/// PHP follows Nette's dumper: single quotes, escaping `'` and a backslash before `'`, `\` or
/// the end, unless a control or format character needs double quotes, which escape `\n`, `\r`,
/// `\t`, `\e`, `\\`, `"`, `$` and write any other such character as `\xXX` (one byte) or `\u{X}`. Python follows the
/// 1.x `printer.py`: ruff's quote choice, ASCII only. Java follows `JavaPoet`: double quotes, the
/// Java escapes, other ISO controls as `\uXXXX`; a newline stays an escape inside one literal.
#[must_use]
pub fn string_literal(text: &str, escapes: StringEscapes) -> String {
    match escapes {
        StringEscapes::Php => php_string_literal(text),
        StringEscapes::Python => python_string_literal(text),
        StringEscapes::Java => java_string_literal(text),
    }
}

fn php_string_literal(text: &str) -> String {
    let needs_double_quotes = text.chars().any(is_php_special);

    if !needs_double_quotes {
        return php_single_quoted(text);
    }

    let mut literal = String::from(DOUBLE_QUOTE);

    for character in text.chars() {
        match character {
            '\r' => literal.push_str("\\r"),
            '\n' => literal.push_str("\\n"),
            '\t' => literal.push_str("\\t"),
            ESCAPE_CHARACTER => literal.push_str("\\e"),
            BACKSLASH => literal.push_str("\\\\"),
            DOUBLE_QUOTE => literal.push_str("\\\""),
            '$' => literal.push_str("\\$"),
            special if is_php_special(special) => push_php_special(&mut literal, special),
            plain => literal.push(plain),
        }
    }

    literal.push(DOUBLE_QUOTE);

    literal
}

// A one-byte character is `\xXX`, a longer one `\u{X}`, as Nette's dumper writes them.
fn push_php_special(literal: &mut String, special: char) {
    let code_point = u32::from(special);

    if special.is_ascii() {
        let _ = write!(literal, "\\x{code_point:02X}");
    } else {
        let _ = write!(literal, "\\u{{{code_point:X}}}");
    }
}

fn php_single_quoted(text: &str) -> String {
    let mut literal = String::from(SINGLE_QUOTE);
    let mut characters = text.chars().peekable();

    while let Some(character) = characters.next() {
        let next = characters.peek().copied();
        let escapes_backslash = character == BACKSLASH
            && next.is_none_or(|next| next == SINGLE_QUOTE || next == BACKSLASH);

        if character == SINGLE_QUOTE || escapes_backslash {
            literal.push(BACKSLASH);
        }

        literal.push(character);
    }

    literal.push(SINGLE_QUOTE);

    literal
}

/// A character of Unicode's "other" category that Nette escapes: a control, a format character
/// or a private-use one. Unassigned code points are not told apart and stay as they are.
fn is_php_special(character: char) -> bool {
    let code_point = u32::from(character);

    character.is_control()
        || matches!(
            code_point,
            0xAD | 0x600..=0x605
                | 0x61C
                | 0x6DD
                | 0x70F
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x2064
                | 0x2066..=0x206F
                | 0xFEFF
                | 0xFFF9..=0xFFFB
                | 0xE000..=0xF8FF
                | 0xF_0000..=0xF_FFFD
                | 0x10_0000..=0x10_FFFD
        )
}

fn python_string_literal(text: &str) -> String {
    let double_quotes = text.matches(DOUBLE_QUOTE).count();
    let single_quotes = text.matches(SINGLE_QUOTE).count();
    let quote = if double_quotes > single_quotes {
        SINGLE_QUOTE
    } else {
        DOUBLE_QUOTE
    };
    let mut literal = String::from(quote);

    for character in text.chars() {
        push_python_escaped(&mut literal, character, quote);
    }

    literal.push(quote);

    literal
}

fn push_python_escaped(literal: &mut String, character: char, quote: char) {
    let code_point = u32::from(character);

    match character {
        _ if character == quote => {
            literal.push(BACKSLASH);
            literal.push(character);
        }
        BACKSLASH => literal.push_str("\\\\"),
        '\n' => literal.push_str("\\n"),
        '\r' => literal.push_str("\\r"),
        '\t' => literal.push_str("\\t"),
        _ if (FIRST_PRINTABLE_ASCII..=LAST_PRINTABLE_ASCII).contains(&code_point) => {
            literal.push(character);
        }
        _ if code_point <= LAST_PRINTABLE_ASCII + 1 => {
            let _ = write!(literal, "\\x{code_point:02x}");
        }
        _ if code_point <= LAST_BASIC_MULTILINGUAL_PLANE => {
            let _ = write!(literal, "\\u{code_point:04x}");
        }
        _ => {
            let _ = write!(literal, "\\U{code_point:08x}");
        }
    }
}

fn java_string_literal(text: &str) -> String {
    let mut literal = String::from(DOUBLE_QUOTE);

    for character in text.chars() {
        match character {
            '\u{8}' => literal.push_str("\\b"),
            '\t' => literal.push_str("\\t"),
            '\n' => literal.push_str("\\n"),
            '\u{C}' => literal.push_str("\\f"),
            '\r' => literal.push_str("\\r"),
            DOUBLE_QUOTE => literal.push_str("\\\""),
            BACKSLASH => literal.push_str("\\\\"),
            control if control.is_control() => {
                let _ = write!(literal, "\\u{:04x}", u32::from(control));
            }
            plain => literal.push(plain),
        }
    }

    literal.push(DOUBLE_QUOTE);

    literal
}

/// The literal of `text` as PHP's `var_export` writes it: single quotes with `\` and `'`
/// escaped and nothing else, a NUL byte as `" . "\0" . "` between two literals.
#[must_use]
pub(crate) fn php_exported_string(text: &str) -> String {
    let pieces: Vec<String> = text
        .split('\0')
        .map(|piece| {
            let escaped = piece
                .replace(BACKSLASH, "\\\\")
                .replace(SINGLE_QUOTE, "\\'");

            format!("{SINGLE_QUOTE}{escaped}{SINGLE_QUOTE}")
        })
        .collect();

    pieces.join(" . \"\\0\" . ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_quotes_plain_text_in_single_quotes_and_escapes_quotes_and_final_backslashes() {
        assert_eq!(
            string_literal("api.not_found", StringEscapes::Php),
            "'api.not_found'"
        );
        assert_eq!(string_literal("it's", StringEscapes::Php), r"'it\'s'");
        assert_eq!(string_literal(r"a\b", StringEscapes::Php), r"'a\b'");
        assert_eq!(string_literal(r"a\", StringEscapes::Php), r"'a\\'");
        assert_eq!(string_literal(r"a\\b", StringEscapes::Php), r"'a\\\b'");
        assert_eq!(string_literal("café $x", StringEscapes::Php), "'café $x'");
        assert_eq!(string_literal(r"a\'", StringEscapes::Php), r"'a\\\''");
    }

    #[test]
    fn php_switches_to_double_quotes_for_a_control_character() {
        assert_eq!(
            string_literal("a\n\"$b\"\\", StringEscapes::Php),
            r#""a\n\"\$b\"\\""#
        );
        assert_eq!(
            string_literal("\u{1}\u{200B}", StringEscapes::Php),
            r#""\x01\u{200B}""#
        );
        assert_eq!(
            string_literal("\u{7F}\u{85}\u{E000}", StringEscapes::Php),
            r#""\x7F\u{85}\u{E000}""#
        );
    }

    #[test]
    fn python_quotes_as_ruff_and_writes_ascii_only() {
        assert_eq!(string_literal("plain", StringEscapes::Python), "\"plain\"");
        assert_eq!(
            string_literal("say \"hi\"", StringEscapes::Python),
            "'say \"hi\"'"
        );
        assert_eq!(string_literal("it's", StringEscapes::Python), "\"it's\"");
        assert_eq!(
            string_literal("\u{7F}\u{1}é\u{1F600}\\\n", StringEscapes::Python),
            "\"\\x7f\\x01\\u00e9\\U0001f600\\\\\\n\""
        );
    }

    #[test]
    fn java_escapes_quotes_backslashes_and_controls_and_keeps_other_text() {
        assert_eq!(
            string_literal("it's \"x\"\\\n\u{1}é", StringEscapes::Java),
            r#""it's \"x\"\\\n\u0001é""#
        );
    }
}
