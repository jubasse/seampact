//! The static path segments a client sends percent-encoded, which no native router matches.

use seampact_ir::Operation;
use seampact_target::IrLocation;

use crate::server_forms::Delivery;
use crate::server_forms::reader::KeptFormsReader;

const ENCODED_SEGMENT_FIX: &str = "Use plain ASCII letters, digits and '-' in that path part.";

/// The delete character: it and every character from it up are in the percent-encode set.
const DELETE: char = '\u{7F}';

/// The characters of the WHATWG URL path percent-encode set, byte by byte, `\`, which a URL
/// parser reads as `/`, and `|`, `[` and `]`, which Tomcat rejects raw: the one set every target
/// refuses. A character outside ASCII is encoded as bytes of the set.
const PERCENT_ENCODED_PATH_SYMBOLS: [char; 11] =
    ['"', '<', '>', '^', '`', '\\', '{', '}', '|', '[', ']'];

impl KeptFormsReader<'_> {
    // Laravel's and Symfony's routers match the decoded path, which the boundary refuses for a
    // percent-encoded static segment, so such a route would answer 404 to every request.
    pub(super) fn read_path(&mut self, operation: &Operation, at: &IrLocation) {
        for segment in operation.path.split('/') {
            if has_contained_placeholder(segment) || !has_percent_encoded_byte(segment) {
                continue;
            }

            self.refusals.waiting_with_fix(
                "path.segment.encoded",
                &format!(
                    "The static path segment '{}', which a client sends percent-encoded,",
                    with_controls_escaped(segment)
                ),
                &at.below(&["path"]),
                Delivery::Consumer,
                ENCODED_SEGMENT_FIX,
            );
        }
    }
}

fn has_percent_encoded_byte(segment: &str) -> bool {
    segment.chars().any(|character| {
        character <= ' ' || character >= DELETE || PERCENT_ENCODED_PATH_SYMBOLS.contains(&character)
    })
}

// A placeholder written whole: `{`, one or more characters that are no brace, then `}`.
fn has_contained_placeholder(segment: &str) -> bool {
    segment.match_indices('{').any(|(open, _)| {
        let after_open = segment.get(open + 1..).unwrap_or_default();
        let name_length = after_open.find(['{', '}']).unwrap_or(after_open.len());

        name_length > 0
            && after_open
                .get(name_length..)
                .is_some_and(|rest| rest.starts_with('}'))
    })
}

// A control character is printed as `\u0007`, never raw, since the CLI prints the message as is.
fn with_controls_escaped(segment: &str) -> String {
    segment
        .chars()
        .map(|character| {
            if character.is_ascii_control() {
                format!("\\u{:04X}", u32::from(character))
            } else {
                character.to_string()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segment_with_a_character_of_the_percent_encode_set_is_flagged() {
        for segment in [
            "a b",
            "a\"b",
            "a<b",
            "a>b",
            "a^b",
            "a`b",
            "a\\b",
            "a|b",
            "a[b",
            "a]b",
            "caf\u{e9}",
            "a\u{7f}",
            "a\u{7}",
        ] {
            assert!(has_percent_encoded_byte(segment), "segment {segment:?}");
        }

        for segment in ["users", "a-b_c.d~e", "v1", ""] {
            assert!(!has_percent_encoded_byte(segment), "segment {segment:?}");
        }
    }

    #[test]
    fn a_whole_placeholder_is_recognised_and_a_broken_one_is_not() {
        assert!(has_contained_placeholder("{id}"));
        assert!(has_contained_placeholder("a{id}b"));
        assert!(has_contained_placeholder("{{x}"));
        assert!(!has_contained_placeholder("{}"));
        assert!(!has_contained_placeholder("{id"));
        assert!(!has_contained_placeholder("id}"));
        assert!(!has_contained_placeholder("{a{b"));
    }

    #[test]
    fn a_control_character_is_printed_escaped() {
        assert_eq!(with_controls_escaped("a\u{7}b"), "a\\u0007b");
        assert_eq!(with_controls_escaped("a\u{7f}"), "a\\u007F");
        assert_eq!(with_controls_escaped("a b"), "a b");
    }
}
