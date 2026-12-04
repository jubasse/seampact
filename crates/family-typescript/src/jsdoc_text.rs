//! Free text written inside a `/** ... */` comment.

/// `text` safe inside a JSDoc comment: `*/` becomes `*\/` and every line break a space.
#[must_use]
pub fn jsdoc_text(text: &str) -> String {
    text.replace("*/", "*\\/")
        .replace("\r\n", " ")
        .replace(['\r', '\n', '\u{2028}', '\u{2029}'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_ordinary_text_as_written() {
        assert_eq!(jsdoc_text("GET /tasks/{id}"), "GET /tasks/{id}");
    }

    #[test]
    fn a_comment_end_cannot_close_the_comment() {
        assert_eq!(
            jsdoc_text("getThing*/ alert(1); /*"),
            "getThing*\\/ alert(1); /*"
        );
        assert_eq!(jsdoc_text("a**/b"), "a**\\/b");
    }

    #[test]
    fn line_breaks_fold_to_one_space() {
        assert_eq!(jsdoc_text("a\r\nb\nc\rd\u{2028}e"), "a b c d e");
    }
}
