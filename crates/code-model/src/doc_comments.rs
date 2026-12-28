//! The `PHPDoc` text of the contract's docs, and the Markdown every language reads in them.

use seampact_ir::Docs;

const COMMENT_CLOSE: &str = "*/";
const COMMENT_CLOSE_DEFANGED: &str = "* /";
const PARAGRAPH_BREAK: &str = "\n\n";
/// The fewest characters of a code fence.
const MIN_FENCE: usize = 3;

/// The summary of `docs`, then its description after a blank line; `None` when both are blank.
#[must_use]
pub fn doc_text(docs: &Docs) -> Option<String> {
    let parts: Vec<&str> = [docs.summary.as_deref(), docs.description.as_deref()]
        .into_iter()
        .flatten()
        .filter(|text| !text.trim().is_empty())
        .collect();

    (!parts.is_empty()).then(|| parts.join(PARAGRAPH_BREAK))
}

/// The text of `docs`, or `fallback` when it has none. A comment end inside the text is defanged, so it cannot close the `PHPDoc` early.
#[must_use]
pub fn doc_comment_of(docs: Option<&Docs>, fallback: &str) -> String {
    let text = docs
        .and_then(doc_text)
        .unwrap_or_else(|| fallback.to_owned());

    text.replace(COMMENT_CLOSE, COMMENT_CLOSE_DEFANGED)
}

/// The fence the Markdown line `content` opens a code block with; none for another line.
#[must_use]
pub fn opening_fence(content: &str) -> Option<String> {
    let marker = content.chars().next()?;
    let fence: String = content
        .chars()
        .take_while(|character| *character == marker)
        .collect();
    let info = content.strip_prefix(&fence)?;
    let is_fence = match marker {
        '`' => !info.contains('`'),
        '~' => true,
        _ => false,
    };

    (is_fence && fence.len() >= MIN_FENCE).then_some(fence)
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
