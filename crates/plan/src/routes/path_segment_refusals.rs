//! The path segments a router cannot read as the contract writes them, refused by name until a
//! form is proven.

use seampact_ir::ContractIr;
use seampact_target::{IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet};

use super::path_placeholder::{contains_placeholder, is_whole_placeholder};
use super::{RefusedSegment, RouterSyntax};

const PARAMETER_PREFIX: char = ':';
const WILDCARD: char = '*';

// A client percent-encodes in a path the controls, the space, DEL and every non-ASCII character,
// and a server refuses or rewrites these (`\` becomes `/`, a brace is a placeholder's, Tomcat
// rejects `|`, `[` and `]`): every target holds the same set.
const UNREACHABLE_PRINTABLE_CHARACTERS: &str = "\"<>^`\\{}|[]";
const ENCODED_SEGMENT_FIX: &str = "Use plain ASCII letters, digits and '-' in that path part.";
const CONTROL_ESCAPE_WIDTH: usize = 4;
const LAST_ENCODED_LOW_CODE_POINT: u32 = 0x20;
const FIRST_ENCODED_HIGH_CODE_POINT: u32 = 0x7f;

const MIXED_DESCRIPTION: &str =
    "A path segment that mixes a placeholder with literal text, such as '{id}:archive',";
const LITERAL_DESCRIPTION: &str =
    "A static path segment that starts with ':' or holds '*', such as ':batch',";

/// The refusals of the segments the router reads as syntax, one refusal per operation and kind: all
/// operations of a kind before the next kind, the kinds in the order of `syntax`.
#[must_use]
pub fn refuse_router_segments(ir: &ContractIr, syntax: &RouterSyntax) -> Vec<Refusal> {
    syntax
        .refused_segments
        .iter()
        .flat_map(|kind| match kind {
            RefusedSegment::Mixed => segment_refusals(
                ir,
                is_mixed_segment,
                NotGeneratedForm::PathSegmentMixed,
                MIXED_DESCRIPTION,
            ),
            RefusedSegment::Literal => segment_refusals(
                ir,
                is_literal_segment,
                NotGeneratedForm::PathSegmentLiteral,
                LITERAL_DESCRIPTION,
            ),
        })
        .collect()
}

/// The refusals of the static segments a client sends percent-encoded or a server cannot read
/// raw, such as `my tasks`: the boundary matches the raw path, so no request would reach the
/// route. One refusal per such segment of each operation.
#[must_use]
pub fn encoded_segment_refusals(ir: &ContractIr) -> Vec<Refusal> {
    ir.operations
        .iter()
        .enumerate()
        .flat_map(|(index, operation)| {
            operation
                .path
                .split('/')
                .filter(|segment| {
                    !contains_placeholder(segment) && is_sent_percent_encoded(segment)
                })
                .map(move |segment| {
                    let mut refusal = refuse_not_generated_yet(
                        NotGeneratedForm::PathSegmentEncoded,
                        &format!(
                            "The static path segment '{}', which a client sends percent-encoded,",
                            with_controls_escaped(segment)
                        ),
                        &IrLocation::operation_location(index, operation.id.clone())
                            .below(&["path"]),
                    );

                    ENCODED_SEGMENT_FIX.clone_into(&mut refusal.fix);

                    refusal
                })
        })
        .collect()
}

fn is_mixed_segment(segment: &str) -> bool {
    contains_placeholder(segment) && !is_whole_placeholder(segment)
}

fn is_literal_segment(segment: &str) -> bool {
    !contains_placeholder(segment)
        && (segment.starts_with(PARAMETER_PREFIX) || segment.contains(WILDCARD))
}

fn segment_refusals(
    ir: &ContractIr,
    is_refused: fn(&str) -> bool,
    form: NotGeneratedForm,
    description: &str,
) -> Vec<Refusal> {
    ir.operations
        .iter()
        .enumerate()
        .filter(|(_, operation)| operation.path.split('/').any(is_refused))
        .map(|(index, operation)| {
            refuse_not_generated_yet(
                form,
                description,
                &IrLocation::operation_location(index, operation.id.clone()).below(&["path"]),
            )
        })
        .collect()
}

fn is_sent_percent_encoded(segment: &str) -> bool {
    segment.chars().any(|character| {
        let code_point = u32::from(character);

        code_point <= LAST_ENCODED_LOW_CODE_POINT
            || code_point >= FIRST_ENCODED_HIGH_CODE_POINT
            || UNREACHABLE_PRINTABLE_CHARACTERS.contains(character)
    })
}

fn with_controls_escaped(segment: &str) -> String {
    segment
        .chars()
        .map(|character| {
            if character.is_control() {
                format!(
                    "\\u{:0width$X}",
                    u32::from(character),
                    width = CONTROL_ESCAPE_WIDTH
                )
            } else {
                character.to_string()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use seampact_target_testing::{TestResult, reference_ir_with};

    use super::*;

    const HONO_LIKE: RouterSyntax = RouterSyntax {
        refused_segments: &[RefusedSegment::Literal, RefusedSegment::Mixed],
    };

    fn ir_with_paths(paths: &[&str]) -> TestResult<ContractIr> {
        reference_ir_with("tasks", |document| {
            let operations = seampact_target_testing::json_items_at_mut(document, "/operations")?;

            operations.truncate(paths.len());

            for (operation, path) in operations.iter_mut().zip(paths) {
                operation["path"] = (*path).into();
            }

            Ok(())
        })
    }

    #[test]
    fn a_segment_that_mixes_a_placeholder_with_text_is_refused_but_a_whole_placeholder_is_not()
    -> TestResult {
        let ir = ir_with_paths(&["/tasks/{id}:archive", "/tasks/{id}", "/a{b}c/d"])?;
        let syntax = RouterSyntax {
            refused_segments: &[RefusedSegment::Mixed],
        };

        let refusals = refuse_router_segments(&ir, &syntax);

        let members: Vec<&str> = refusals
            .iter()
            .filter_map(|refusal| refusal.member.as_deref())
            .collect();
        assert_eq!(members, ["/operations/0/path", "/operations/2/path"]);
        assert_eq!(refusals[0].code, "path.segment.mixed.unsupported");
        assert!(refusals[0].message.starts_with(
            "A path segment that mixes a placeholder with literal text, such as '{id}:archive', in operation '"
        ));

        Ok(())
    }

    #[test]
    fn a_static_segment_that_starts_with_a_colon_or_holds_a_star_is_refused() -> TestResult {
        let ir = ir_with_paths(&["/tasks/:batch", "/files/*", "/tasks/{id}", "/a:b/c"])?;
        let syntax = RouterSyntax {
            refused_segments: &[RefusedSegment::Literal],
        };

        let refusals = refuse_router_segments(&ir, &syntax);

        let members: Vec<&str> = refusals
            .iter()
            .filter_map(|refusal| refusal.member.as_deref())
            .collect();
        assert_eq!(members, ["/operations/0/path", "/operations/1/path"]);
        assert_eq!(refusals[0].code, "path.segment.literal.unsupported");

        Ok(())
    }

    #[test]
    fn all_operations_of_a_kind_come_before_the_next_kind() -> TestResult {
        let ir = ir_with_paths(&["/a/{id}:x", "/b/:y", "/c/{id}:z"])?;

        let refusals = refuse_router_segments(&ir, &HONO_LIKE);

        let codes_and_members: Vec<(&str, &str)> = refusals
            .iter()
            .map(|refusal| {
                (
                    refusal.code.as_str(),
                    refusal.member.as_deref().unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            codes_and_members,
            [
                ("path.segment.literal.unsupported", "/operations/1/path"),
                ("path.segment.mixed.unsupported", "/operations/0/path"),
                ("path.segment.mixed.unsupported", "/operations/2/path"),
            ]
        );

        Ok(())
    }

    #[test]
    fn a_router_with_no_refused_segment_refuses_nothing() -> TestResult {
        let ir = ir_with_paths(&["/a/{id}:x", "/b/:y"])?;

        let refusals = refuse_router_segments(
            &ir,
            &RouterSyntax {
                refused_segments: &[],
            },
        );

        assert_eq!(refusals, []);

        Ok(())
    }

    #[test]
    fn a_segment_is_sent_percent_encoded_from_the_space_to_the_non_ascii() {
        for encoded in [
            " ",
            "\t",
            "a b",
            "\u{7f}",
            "é",
            "\u{1F600}",
            "\"",
            "<",
            ">",
            "^",
            "`",
            "\\",
            "{",
            "}",
            "|",
            "[",
            "]",
        ] {
            assert!(is_sent_percent_encoded(encoded), "{encoded:?}");
        }

        for plain in [
            "",
            "tasks",
            "a-b_c.d~e",
            "!",
            "#",
            "$",
            "&",
            "'",
            "(",
            ")",
            "*",
            "+",
            ",",
            ":",
            ";",
            "=",
            "?",
            "@",
            "%",
            "\u{7e}",
            "\u{21}",
        ] {
            assert!(!is_sent_percent_encoded(plain), "{plain:?}");
        }
    }

    #[test]
    fn controls_are_escaped_as_four_upper_case_hex_digits() {
        assert_eq!(
            with_controls_escaped("a\u{0}b\u{1f}\u{7f}\u{9f}c"),
            "a\\u0000b\\u001F\\u007F\\u009Fc"
        );
        assert_eq!(with_controls_escaped("a b\u{a0}é"), "a b\u{a0}é");
    }

    #[test]
    fn an_encoded_segment_is_refused_once_per_segment_with_its_own_fix() -> TestResult {
        let ir = ir_with_paths(&["/my tasks/{id}/é", "/plain/{id}", "/a b/{x y}"])?;

        let refusals = encoded_segment_refusals(&ir);

        let messages: Vec<&str> = refusals
            .iter()
            .map(|refusal| refusal.message.as_str())
            .collect();
        assert_eq!(refusals.len(), 3);
        assert!(messages[0].starts_with(
            "The static path segment 'my tasks', which a client sends percent-encoded, in operation '"
        ));
        assert!(messages[1].starts_with("The static path segment 'é', which"));
        assert!(messages[2].starts_with("The static path segment 'a b', which"));
        assert_eq!(refusals[0].code, "path.segment.encoded.unsupported");
        assert_eq!(refusals[0].fix, ENCODED_SEGMENT_FIX);
        assert_eq!(refusals[0].member.as_deref(), Some("/operations/0/path"));

        Ok(())
    }
}
