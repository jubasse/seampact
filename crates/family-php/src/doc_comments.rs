//! The `PHPDoc` text of the contract's docs.

use seampact_ir::Docs;

const COMMENT_CLOSE: &str = "*/";
const COMMENT_CLOSE_DEFANGED: &str = "* /";
const PARAGRAPH_BREAK: &str = "\n\n";

/// The summary of `docs`, then its description after a blank line; `fallback` when it has
/// neither. A comment end inside the text is defanged, so it cannot close the `PHPDoc` early.
#[must_use]
pub fn doc_comment_of(docs: Option<&Docs>, fallback: &str) -> String {
    let parts: Vec<&str> = docs
        .into_iter()
        .flat_map(|docs| [docs.summary.as_deref(), docs.description.as_deref()])
        .flatten()
        .filter(|text| !text.trim().is_empty())
        .collect();

    let text = if parts.is_empty() {
        fallback.to_owned()
    } else {
        parts.join(PARAGRAPH_BREAK)
    };

    text.replace(COMMENT_CLOSE, COMMENT_CLOSE_DEFANGED)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn docs(summary: Option<&str>, description: Option<&str>) -> Docs {
        Docs {
            summary: summary.map(str::to_owned),
            description: description.map(str::to_owned),
        }
    }

    #[test]
    fn the_summary_comes_first_then_the_description_after_a_blank_line() {
        let written = docs(Some("Lists tasks."), Some("Newest first."));

        assert_eq!(
            doc_comment_of(Some(&written), "fallback"),
            "Lists tasks.\n\nNewest first."
        );
    }

    #[test]
    fn a_blank_part_is_left_out_and_no_docs_give_the_fallback() {
        let blank_summary = docs(Some("  "), Some("Only this."));

        assert_eq!(
            doc_comment_of(Some(&blank_summary), "fallback"),
            "Only this."
        );
        assert_eq!(doc_comment_of(None, "fallback"), "fallback");
        assert_eq!(
            doc_comment_of(Some(&docs(None, None)), "fallback"),
            "fallback"
        );
    }

    #[test]
    fn a_comment_end_in_the_text_cannot_close_the_comment() {
        let written = docs(Some("Ends */ early."), None);

        assert_eq!(doc_comment_of(Some(&written), ""), "Ends * / early.");
        assert_eq!(doc_comment_of(None, "fallback */"), "fallback * /");
    }
}
