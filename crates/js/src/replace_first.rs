//! `String.prototype.replace` with a string pattern: the first match only, with the
//! replacement's `$` patterns substituted.

/// The marker that starts a substitution pattern in a replacement text.
const PATTERN_MARKER: char = '$';

/// Replaces the first `pattern` in `text` as JavaScript's `text.replace(pattern, replacement)`
/// does with a string pattern.
///
/// In `replacement`, `$$` gives `$`, `$&` the matched pattern, `` $` `` the text before the
/// match and `$'` the text after it. Any other `$` sequence (`$1`, `$<name>`, a final `$`)
/// stays literal, since a string pattern has no captures. A `text` without `pattern` is
/// returned unchanged.
#[must_use]
pub fn replace_first(text: &str, pattern: &str, replacement: &str) -> String {
    let Some((before_match, after_match)) = text.split_once(pattern) else {
        return text.to_owned();
    };

    let mut replaced = String::with_capacity(text.len() + replacement.len());

    replaced.push_str(before_match);
    push_substituted(
        &mut replaced,
        replacement,
        pattern,
        before_match,
        after_match,
    );
    replaced.push_str(after_match);

    replaced
}

fn push_substituted(
    replaced: &mut String,
    replacement: &str,
    matched: &str,
    before_match: &str,
    after_match: &str,
) {
    let mut characters = replacement.chars().peekable();

    while let Some(character) = characters.next() {
        if character != PATTERN_MARKER {
            replaced.push(character);

            continue;
        }

        let substitution = match characters.peek() {
            Some('$') => Some("$"),
            Some('&') => Some(matched),
            Some('`') => Some(before_match),
            Some('\'') => Some(after_match),
            _ => None,
        };

        match substitution {
            Some(substituted) => {
                replaced.push_str(substituted);
                characters.next();
            }
            None => replaced.push(PATTERN_MARKER),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::replace_first;

    const TEMPLATE: &str = "order[{key}]";
    const KEY_PLACEHOLDER: &str = "{key}";

    #[test]
    fn substitutes_the_four_patterns_as_javascript_does() {
        let cases = [
            ("a$&b", "order[a{key}b]"),
            ("a$$b", "order[a$b]"),
            ("a$`b", "order[aorder[b]"),
            ("a$'b", "order[a]b]"),
        ];

        for (key, expected) in cases {
            assert_eq!(
                replace_first(TEMPLATE, KEY_PLACEHOLDER, key),
                expected,
                "key {key:?}"
            );
        }
    }

    #[test]
    fn keeps_capture_patterns_and_a_final_marker_literal() {
        let cases = [
            ("a$1b", "order[a$1b]"),
            ("a$<n>b", "order[a$<n>b]"),
            ("ab$", "order[ab$]"),
        ];

        for (key, expected) in cases {
            assert_eq!(
                replace_first(TEMPLATE, KEY_PLACEHOLDER, key),
                expected,
                "key {key:?}"
            );
        }
    }

    #[test]
    fn replaces_the_first_match_only() {
        assert_eq!(
            replace_first("{key}-{key}", KEY_PLACEHOLDER, "x"),
            "x-{key}"
        );
    }

    #[test]
    fn returns_the_text_unchanged_without_a_match() {
        assert_eq!(replace_first("order", KEY_PLACEHOLDER, "x"), "order");
    }
}
