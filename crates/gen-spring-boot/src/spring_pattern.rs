//! The `PathPatternParser` pattern of a contract path, and the paths it refuses.

use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

const PLACEHOLDER_START: char = '{';
const PLACEHOLDER_END: char = '}';
const PATTERN_WILDCARD: char = '*';
const SEGMENT_SEPARATOR: char = '/';
const SYNTAX_SEGMENT_FIX: &str =
    "Give the segment its own path parameter, or rename it without '{', '}' or '*'.";
const ENCODED_SEGMENT_FIX: &str = "Use plain ASCII letters, digits and '-' in that path part.";
// Characters a client percent-encodes in a path besides controls, space and every character above
// ASCII.
const ENCODED_PUNCTUATION: [char; 9] = ['"', '<', '>', '^', '`', '\\', '|', '[', ']'];
const LAST_CONTROL_OR_SPACE: char = '\u{20}';
const DELETE: char = '\u{7F}';

/// The pattern of `path`: each `{name}` segment becomes `{p1}`, `{p2}`... in order, and a static
/// segment is kept as is (a `:` in it is literal). A static segment holding `{`, `}` or `*`, one
/// a client sends percent-encoded, or a segment mixing a placeholder with text, is refused by
/// name at `at`; the answer is then `None`.
pub fn spring_pattern(path: &str, at: &IrLocation, refusals: &mut Refusals) -> Option<String> {
    let mut position = 0;
    let mut refused = false;
    let mut segments: Vec<String> = Vec::new();

    for segment in path.split(SEGMENT_SEPARATOR) {
        if is_placeholder(segment) {
            position += 1;
            segments.push(format!("{{p{position}}}"));

            continue;
        }

        if let Some(refusal) = refusal_of(segment) {
            refused = true;
            refusals.add(
                &format!("{}.unsupported", refusal.form),
                format!("{}, at {}.", refusal.description, at.member),
                refusal.fix,
                at,
            );
        }

        segments.push(segment.to_owned());
    }

    (!refused).then(|| segments.join("/"))
}

struct PathRefusal {
    form: &'static str,
    description: String,
    fix: &'static str,
}

fn refusal_of(segment: &str) -> Option<PathRefusal> {
    if segment.contains([PLACEHOLDER_START, PLACEHOLDER_END]) && holds_placeholder_text(segment) {
        return Some(PathRefusal {
            form: "path.segment.mixed",
            description: format!(
                "The segment '{segment}' mixes a placeholder with literal text, which Spring's patterns do not read as the contract does"
            ),
            fix: SYNTAX_SEGMENT_FIX,
        });
    }

    if segment.contains([PLACEHOLDER_START, PLACEHOLDER_END, PATTERN_WILDCARD]) {
        return Some(PathRefusal {
            form: "path.segment.literal",
            description: format!(
                "The static segment '{segment}' holds '{{', '}}' or '*', which Spring's patterns read as syntax"
            ),
            fix: SYNTAX_SEGMENT_FIX,
        });
    }

    if segment.chars().any(is_percent_encoded) {
        return Some(PathRefusal {
            form: "path.segment.encoded",
            description: format!(
                "The static path segment '{}', which a client sends percent-encoded, never matches the raw path the boundary routes",
                with_controls_escaped(segment)
            ),
            fix: ENCODED_SEGMENT_FIX,
        });
    }

    None
}

// A whole segment of one `{name}`.
fn is_placeholder(segment: &str) -> bool {
    segment.chars().count() > 2
        && segment.starts_with(PLACEHOLDER_START)
        && segment.ends_with(PLACEHOLDER_END)
        && segment.matches(PLACEHOLDER_START).count() == 1
        && segment.matches(PLACEHOLDER_END).count() == 1
}

// Whether a `{` is followed by at least one character, none of them a brace, then a `}`.
fn holds_placeholder_text(segment: &str) -> bool {
    segment.match_indices(PLACEHOLDER_START).any(|(start, _)| {
        let after = segment.get(start + 1..).unwrap_or_default();
        let name_length = after
            .find([PLACEHOLDER_START, PLACEHOLDER_END])
            .unwrap_or(after.len());

        name_length > 0
            && after
                .get(name_length..)
                .is_some_and(|rest| rest.starts_with(PLACEHOLDER_END))
    })
}

fn is_percent_encoded(character: char) -> bool {
    character <= LAST_CONTROL_OR_SPACE
        || character >= DELETE
        || character == PLACEHOLDER_START
        || character == PLACEHOLDER_END
        || ENCODED_PUNCTUATION.contains(&character)
}

// A control character is printed as `\u0007`, never raw, since the CLI prints the message as is.
fn with_controls_escaped(segment: &str) -> String {
    segment
        .chars()
        .map(|character| {
            if character.is_control() && character.is_ascii() {
                format!("\\u{:04X}", u32::from(character))
            } else {
                character.to_string()
            }
        })
        .collect()
}
