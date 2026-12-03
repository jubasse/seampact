//! The wire names `VineJS`'s field paths and compiled validators cannot hold exactly.

use seampact_family_typescript::string_literal;
use seampact_plan::validators::WireNameLimit;
use seampact_target::NotGeneratedForm;

const LINE_SEPARATOR: char = '\u{2028}';
const PARAGRAPH_SEPARATOR: char = '\u{2029}';

/// The characters that break a path or a compiled validator, beside the control characters.
const UNSAFE_CHARACTERS: [char; 8] = [
    '.',
    '[',
    ']',
    '\'',
    '"',
    '\\',
    LINE_SEPARATOR,
    PARAGRAPH_SEPARATOR,
];

/// `VineJS` writes the path of an issue as one dotted string, `a.0.c`: a name with a dot or a
/// bracket, or an empty one, cannot be told from a nested path in it. `VineJS` also compiles each
/// name into JavaScript source unescaped: a quote, a backslash, a line break or another control
/// character breaks that source or runs as code.
pub static VINE_WIRE_NAME_LIMIT: WireNameLimit = WireNameLimit {
    is_unsafe: is_unsafe_wire_name,
    form: NotGeneratedForm::WireNameVinePath,
    description: wire_name_description,
};

fn is_unsafe_wire_name(wire_name: &str) -> bool {
    wire_name.is_empty()
        || wire_name
            .chars()
            .any(|character| character.is_control() || UNSAFE_CHARACTERS.contains(&character))
}

fn wire_name_description(wire_name: &str) -> String {
    format!(
        "The wire name {}, which VineJS's field paths and compiled validators cannot hold exactly,",
        string_literal(wire_name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_an_empty_name_a_path_character_and_a_control_character() {
        for name in [
            "",
            "a.b",
            "a[0]",
            "a]",
            "it's",
            "a\"b",
            "a\\b",
            "a\nb",
            "a\u{7f}",
            "a\u{85}",
            "a\u{2028}",
            "a\u{2029}",
        ] {
            assert!(is_unsafe_wire_name(name), "{name:?}");
        }
    }

    #[test]
    fn keeps_a_plain_name_and_a_non_ascii_letter() {
        for name in ["id", "user-name", "clé", "a b", "\u{a0}"] {
            assert!(!is_unsafe_wire_name(name), "{name:?}");
        }
    }

    #[test]
    fn describes_the_name_as_a_json_string() {
        assert_eq!(
            wire_name_description("a\"b"),
            "The wire name \"a\\\"b\", which VineJS's field paths and compiled validators cannot hold exactly,"
        );
    }
}
