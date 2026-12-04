//! Free text written inside a `/** ... */` comment.

/// `text` safe inside a `JSDoc` comment: `*/` becomes `*\/`, so the text cannot close the comment.
///
/// Line breaks stay as they are: a block comment may span lines.
#[must_use]
pub fn jsdoc_text(text: &str) -> String {
    text.replace("*/", "*\\/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_ordinary_text_as_written() {
        assert_eq!(jsdoc_text("GET /tasks/{id}"), "GET /tasks/{id}");
        assert_eq!(jsdoc_text("a\nb\u{2028}c"), "a\nb\u{2028}c");
    }

    #[test]
    fn a_comment_end_cannot_close_the_comment() {
        assert_eq!(
            jsdoc_text("getThing*/ alert(1); /*"),
            "getThing*\\/ alert(1); /*"
        );
        assert_eq!(jsdoc_text("a**/b"), "a**\\/b");
    }
}
