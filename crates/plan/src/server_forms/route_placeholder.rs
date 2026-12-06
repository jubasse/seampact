//! The names of a route's placeholders on the PHP targets (`RoutePlaceholder.php`): each input
//! property's name (`{taskId}`), so route generation, a route's parameters and model binding
//! read it by name.
//!
//! Symfony's route compiler, which Laravel uses too, takes at most 32 characters, so a longer
//! name keeps a positional one (`{p2}` for the second placeholder), which the boundary never
//! reads.

/// The most characters a placeholder name takes in Symfony's route compiler.
pub const PLACEHOLDER_MAX_LENGTH: usize = 32;

/// The requirement of every placeholder: one whole segment, as Symfony's default, so no app
/// pattern narrows it.
pub const SEGMENT_REQUIREMENT: &str = "[^/]++";

const POSITIONAL_PREFIX: &str = "p";

/// The wire name inside a path segment that is one whole placeholder, `{taskId}`: the pattern
/// `^\{[^{}/]+\}$`.
#[must_use]
pub fn placeholder_wire_name(segment: &str) -> Option<&str> {
    let name = segment
        .strip_prefix('{')
        .and_then(|after_open| after_open.strip_suffix('}'))?;

    (!name.is_empty() && !name.contains(['{', '}', '/'])).then_some(name)
}

/// The placeholders of the path segments `segments`, in path order, or `None` when a parameter
/// yields no name (`member_identifier` answers `None`: refused with its input type).
#[must_use]
pub fn placeholder_names_of(
    segments: &[&str],
    member_identifier: impl Fn(&str) -> Option<String>,
) -> Option<Vec<String>> {
    let named: Vec<String> = segments
        .iter()
        .filter_map(|segment| placeholder_wire_name(segment))
        .map(member_identifier)
        .collect::<Option<_>>()?;

    let placeholders = named
        .iter()
        .enumerate()
        .map(|(position, name)| {
            if name.len() > PLACEHOLDER_MAX_LENGTH {
                positional_name(position + 1, &named)
            } else {
                name.clone()
            }
        })
        .collect();

    Some(placeholders)
}

// The prefix is repeated until the name is no other placeholder's.
fn positional_name(ordinal: usize, named: &[String]) -> String {
    let mut placeholder = format!("{POSITIONAL_PREFIX}{ordinal}");

    while named.contains(&placeholder) {
        placeholder = format!("{POSITIONAL_PREFIX}{placeholder}");
    }

    placeholder
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identifier(wire_name: &str) -> Option<String> {
        (wire_name != "no identifier").then(|| wire_name.to_owned())
    }

    #[test]
    fn a_segment_is_a_placeholder_when_it_is_one_whole_name_in_braces() {
        assert_eq!(placeholder_wire_name("{taskId}"), Some("taskId"));
        assert_eq!(placeholder_wire_name("{}"), None);
        assert_eq!(placeholder_wire_name("{a{b}"), None);
        assert_eq!(placeholder_wire_name("{a}b"), None);
        assert_eq!(placeholder_wire_name("tasks"), None);
        assert_eq!(placeholder_wire_name("{a/b}"), None);
    }

    #[test]
    fn the_placeholders_are_the_names_in_path_order() {
        let names = placeholder_names_of(&["v1", "{channelId}", "tasks", "{taskId}"], identifier);

        assert_eq!(
            names,
            Some(vec!["channelId".to_owned(), "taskId".to_owned()])
        );
    }

    #[test]
    fn a_name_without_an_identifier_yields_no_placeholders() {
        assert_eq!(
            placeholder_names_of(&["{taskId}", "{no identifier}"], identifier),
            None
        );
    }

    #[test]
    fn a_name_past_the_limit_is_positional_and_never_another_placeholders_name() {
        let long_name = "a".repeat(PLACEHOLDER_MAX_LENGTH + 1);
        let at_limit = "b".repeat(PLACEHOLDER_MAX_LENGTH);
        let segments = [
            format!("{{{long_name}}}"),
            format!("{{{at_limit}}}"),
            "{p1}".to_owned(),
        ];
        let segments: Vec<&str> = segments.iter().map(String::as_str).collect();

        assert_eq!(
            placeholder_names_of(&segments, identifier),
            Some(vec!["pp1".to_owned(), at_limit, "p1".to_owned()])
        );
    }
}
