//! The MSW path of a contract path, and the routes whose requests a handler lets through to
//! another: MSW reads a handler path with path-to-regexp, so literal text is written as the URL
//! carries it, then escaped.

use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, Operation};
use seampact_plan::routes::compare_route_specificity;
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, TargetFailure, refuse_not_generated_yet,
};
use url::Url;

const URL_BASE: &str = "http://mock.invalid";

/// The characters path-to-regexp reads as syntax, which literal text escapes.
const ROUTE_SYNTAX: [char; 8] = [':', '(', ')', '+', '?', '{', '}', '\\'];

/// MSW turns `*` into a wildcard before path-to-regexp reads the path, and `:` before digits at a
/// segment's end into a port escape, so neither can be written as literal text.
const WILDCARD: char = '*';
const PORT_ESCAPE: char = ':';

const UNESCAPABLE_LITERAL_DESCRIPTION: &str =
    "A static path segment that holds '*' or ends in ':' and digits, such as 'tasks:2024',";

/// The MSW path of a contract path: `{channelId}` becomes `:channelId`, and literal text matches
/// only itself.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a literal the URL parser cannot read.
pub fn mock_path_of(contract_path: &str) -> Result<String, TargetFailure> {
    let mut mock_path = String::new();

    for (index, part) in split_keeping_params(contract_path).into_iter().enumerate() {
        if index % 2 == 1 {
            mock_path.push(':');
            mock_path.push_str(part);
        } else {
            mock_path.push_str(&escaped_literal(part)?);
        }
    }

    Ok(mock_path)
}

/// `path.split(/\{([^}]+)\}/g)`: the literal texts and the param names, alternating, a literal
/// first and last.
fn split_keeping_params(path: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = path;

    while let Some((literal, name, after)) = next_param(rest) {
        parts.push(literal);
        parts.push(name);
        rest = after;
    }

    parts.push(rest);

    parts
}

/// The text before the first `{name}`, the name and the text after it; a `{` whose braces hold no
/// name does not start a param.
fn next_param(text: &str) -> Option<(&str, &str, &str)> {
    text.match_indices('{').find_map(|(open, _)| {
        let (literal, from_open) = text.split_at_checked(open)?;
        let (name, after) = from_open.strip_prefix('{')?.split_once('}')?;

        (!name.is_empty()).then_some((literal, name, after))
    })
}

fn escaped_literal(text: &str) -> Result<String, TargetFailure> {
    if text.is_empty() {
        return Ok(String::new());
    }

    let url = Url::parse(&format!("{URL_BASE}/{text}")).map_err(|error| {
        InternalError::new(format!("the path text '{text}' is not a URL path: {error}"))
    })?;
    let mut escaped = String::new();

    for character in url.path().chars().skip(1) {
        if ROUTE_SYNTAX.contains(&character) {
            escaped.push('\\');
        }

        escaped.push(character);
    }

    Ok(escaped)
}

/// Whether `segment` is one `{name}` and nothing else, the pattern `^\{[^}]+\}$`.
fn is_whole_path_param(segment: &str) -> bool {
    let Some(inner) = segment
        .strip_prefix('{')
        .and_then(|after_open| after_open.strip_suffix('}'))
    else {
        return false;
    };

    !inner.is_empty() && !inner.contains('}')
}

/// Whether `segment` holds `*`, or ends in `:` and one digit or more, the pattern `\*|:\d+$`.
fn is_unescapable_literal(segment: &str) -> bool {
    if segment.contains(WILDCARD) {
        return true;
    }

    let without_digits = segment.trim_end_matches(|character: char| character.is_ascii_digit());

    without_digits.len() < segment.len() && without_digits.ends_with(PORT_ESCAPE)
}

/// The refusals of the operations with a static segment MSW cannot read as written, one per
/// operation.
#[must_use]
pub fn unescapable_segment_refusals(ir: &ContractIr) -> Vec<Refusal> {
    ir.operations
        .iter()
        .enumerate()
        .filter(|(_, operation)| {
            operation
                .path
                .split('/')
                .any(|segment| !is_whole_path_param(segment) && is_unescapable_literal(segment))
        })
        .map(|(index, operation)| {
            refuse_not_generated_yet(
                NotGeneratedForm::PathSegmentLiteral,
                UNESCAPABLE_LITERAL_DESCRIPTION,
                &IrLocation::operation_location(index, operation.id.clone()).below(&["path"]),
            )
        })
        .collect()
}

/// The MSW paths of the operations with the same method whose route comes before this one and
/// matches a URL it matches too (`/tasks/search` for `/tasks/{taskId}`): the handler lets such a
/// request through to their handler.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a path [`mock_path_of`] cannot write.
pub fn shadowing_sibling_paths(
    operation: &Operation,
    ir: &ContractIr,
) -> Result<Vec<String>, TargetFailure> {
    ir.operations
        .iter()
        .filter(|sibling| {
            sibling.id != operation.id
                && sibling.method == operation.method
                && compare_route_specificity(&sibling.path, &operation.path).is_lt()
                && routes_overlap(&sibling.path, &operation.path)
        })
        .map(|sibling| mock_path_of(&sibling.path))
        .collect()
}

fn routes_overlap(left_path: &str, right_path: &str) -> bool {
    let left_segments: Vec<&str> = left_path.split('/').collect();
    let right_segments: Vec<&str> = right_path.split('/').collect();

    left_segments.len() == right_segments.len()
        && left_segments
            .iter()
            .zip(&right_segments)
            .all(|(left, right)| {
                left == right || is_whole_path_param(left) || is_whole_path_param(right)
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_param_becomes_a_colon_name_and_literal_text_stays() -> Result<(), TargetFailure> {
        assert_eq!(
            mock_path_of("/channels/{channelId}/messages/{id}")?,
            "/channels/:channelId/messages/:id"
        );
        assert_eq!(mock_path_of("/tasks")?, "/tasks");
        assert_eq!(mock_path_of("{a}{b}")?, ":a:b");

        Ok(())
    }

    #[test]
    fn braces_without_a_name_are_literal_text_and_escaped() -> Result<(), TargetFailure> {
        assert_eq!(mock_path_of("/a/{}")?, "/a/%7B%7D");
        assert_eq!(mock_path_of("/a{{b}")?, "/a:{b");

        Ok(())
    }

    #[test]
    fn literal_text_is_percent_encoded_as_a_url_path_then_route_syntax_is_escaped()
    -> Result<(), TargetFailure> {
        assert_eq!(mock_path_of("/a:b")?, "/a\\:b");
        assert_eq!(mock_path_of("/a(b)+c")?, "/a\\(b\\)\\+c");
        assert_eq!(mock_path_of("/a b")?, "/a%20b");
        assert_eq!(mock_path_of("/é")?, "/%C3%A9");
        assert_eq!(mock_path_of("/a/./b/../c")?, "/a/c");

        Ok(())
    }

    #[test]
    fn a_question_mark_or_hash_ends_the_url_path() -> Result<(), TargetFailure> {
        assert_eq!(mock_path_of("/a?b")?, "/a");
        assert_eq!(mock_path_of("/a#b")?, "/a");

        Ok(())
    }

    #[test]
    fn a_segment_with_a_wildcard_or_a_port_escape_cannot_be_written() {
        assert!(is_unescapable_literal("a*b"));
        assert!(is_unescapable_literal("tasks:2024"));
        assert!(is_unescapable_literal(":1"));
        assert!(!is_unescapable_literal("tasks:"));
        assert!(!is_unescapable_literal("tasks:2024a"));
        assert!(!is_unescapable_literal("tasks2024"));
        assert!(!is_unescapable_literal(""));
    }

    #[test]
    fn a_whole_param_is_one_braced_name() {
        assert!(is_whole_path_param("{id}"));
        assert!(!is_whole_path_param("{}"));
        assert!(!is_whole_path_param("{id}x"));
    }

    #[test]
    fn routes_overlap_when_each_segment_is_equal_or_a_whole_param() {
        assert!(routes_overlap("/tasks/search", "/tasks/{taskId}"));
        assert!(routes_overlap("/tasks/{a}", "/tasks/{b}"));
        assert!(!routes_overlap("/tasks/search", "/tasks/other"));
        assert!(!routes_overlap("/tasks", "/tasks/{taskId}"));
        assert!(!routes_overlap("/tasks/a{id}", "/tasks/b{id}"));
    }

    fn tasks_with_path(
        operation_id: &str,
        path: &str,
    ) -> Result<ContractIr, Box<dyn std::error::Error>> {
        let mut ir = seampact_target_testing::reference_ir("tasks")?;

        for operation in &mut ir.operations {
            if operation.id.as_str() == operation_id {
                path.clone_into(&mut operation.path);
            }
        }

        Ok(ir)
    }

    #[test]
    fn a_static_segment_msw_reads_as_syntax_is_refused_by_name()
    -> Result<(), Box<dyn std::error::Error>> {
        let ir = tasks_with_path("health", "/v1/health:2024")?;

        let codes: Vec<String> = unescapable_segment_refusals(&ir)
            .into_iter()
            .map(|refusal| refusal.code)
            .collect();

        assert_eq!(codes, ["path.segment.literal.unsupported"]);

        Ok(())
    }

    #[test]
    fn a_template_route_lets_through_the_same_method_siblings_that_match_first()
    -> Result<(), Box<dyn std::error::Error>> {
        let ir = seampact_target_testing::reference_ir("tasks")?;
        let mut archive_task = ir
            .operations
            .iter()
            .find(|operation| operation.id.as_str() == "archiveTask")
            .ok_or("the reference contract has no archiveTask")?
            .clone();

        archive_task.path = "/v1/channels/{channelId}/tasks/{taskId}".to_owned();

        assert_eq!(
            shadowing_sibling_paths(&archive_task, &ir)?,
            [
                "/v1/channels/:channelId/tasks/batch",
                "/v1/channels/:channelId/tasks/search"
            ]
        );

        Ok(())
    }
}
