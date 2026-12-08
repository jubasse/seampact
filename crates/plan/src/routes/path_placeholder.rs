//! The `{name}` placeholders of a contract path segment.

/// Whether `segment` holds a placeholder, the pattern `\{[^}]+\}`.
#[must_use]
pub fn contains_placeholder(segment: &str) -> bool {
    segment.match_indices('{').any(|(open, _)| {
        let closing = segment
            .get(open + 1..)
            .and_then(|after_open| after_open.find('}'));

        matches!(closing, Some(close) if close > 0)
    })
}

/// Whether `segment` is one placeholder and nothing else, the pattern `^\{[^}]+\}$`.
#[must_use]
pub fn is_whole_placeholder(segment: &str) -> bool {
    let Some(inner) = segment
        .strip_prefix('{')
        .and_then(|after_open| after_open.strip_suffix('}'))
    else {
        return false;
    };

    !inner.is_empty() && !inner.contains('}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_placeholder_needs_a_name_between_its_braces() {
        assert!(contains_placeholder("{id}"));
        assert!(contains_placeholder("a{id}b"));
        assert!(contains_placeholder("{}{x}"));
        assert!(!contains_placeholder("{}"));
        assert!(!contains_placeholder("{id"));
        assert!(!contains_placeholder("id}"));
        assert!(!contains_placeholder(""));
    }

    #[test]
    fn a_whole_placeholder_has_no_other_text_and_no_closing_brace_inside() {
        assert!(is_whole_placeholder("{id}"));
        assert!(is_whole_placeholder("{a{b}"));
        assert!(!is_whole_placeholder("{id}:archive"));
        assert!(!is_whole_placeholder("x{id}"));
        assert!(!is_whole_placeholder("{a}}"));
        assert!(!is_whole_placeholder("{}"));
        assert!(!is_whole_placeholder("{"));
        assert!(!is_whole_placeholder(""));
    }
}
