//! The doc comment of a contract's docs, safe for `rustdoc`, clippy and the compiler.
//!
//! The text stays Markdown, without what Rust would read as something else: a link to an item, raw HTML, or a code
//! block that `cargo test` compiles.

use seampact_code_model::doc_text;
use seampact_ir::Docs;

/// The deepest indentation Markdown does not read as a code block.
const MAX_INDENT: usize = 3;
/// The fewest characters of a code fence.
const MIN_FENCE: usize = 3;
/// The language of every code block: without one, `cargo test` compiles it as Rust.
const FENCE_LANGUAGE: &str = "text";
const DEPRECATED_LINE: &str = "/// Deprecated.";
const TAB: &str = "    ";
const URL_SCHEMES: [&str; 2] = ["https://", "http://"];

/// The `///` lines of `docs`; none without text.
pub(crate) fn doc_comment(docs: &Docs) -> Vec<String> {
    let Some(text) = doc_text(docs) else {
        return Vec::new();
    };
    let mut markdown = MarkdownLines::default();

    for line in text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim_matches('\n')
        .split('\n')
    {
        markdown.read(&visible(line));
    }

    markdown
        .finish()
        .iter()
        .map(|line| format!("/// {line}").trim_end().to_owned())
        .collect()
}

/// The `///` lines of a declaration: its `docs`, then a last line when the contract deprecates it.
///
/// Not the attribute `#[deprecated]`, which would warn inside the generated code.
pub(crate) fn declaration_comment(docs: &Docs, deprecated: Option<bool>) -> Vec<String> {
    let mut lines = doc_comment(docs);

    if deprecated != Some(true) {
        return lines;
    }

    if !lines.is_empty() {
        lines.push("///".to_owned());
    }

    lines.push(DEPRECATED_LINE.to_owned());

    lines
}

/// An open code block: its fence, and the indentation its lines share.
struct CodeBlock {
    fence: String,
    indent: usize,
}

#[derive(Default)]
struct MarkdownLines {
    lines: Vec<String>,
    code: Option<CodeBlock>,
    is_in_list: bool,
}

impl MarkdownLines {
    fn read(&mut self, line: &str) {
        let content = line.trim();
        let indent = line.len() - line.trim_start().len();

        if let Some(code) = &self.code {
            let is_closing =
                content.starts_with(&code.fence) && content.trim_matches(['`', '~']).is_empty();

            if is_closing {
                self.lines.push(code.fence.clone());
                self.code = None;
            } else {
                let kept = indent.min(code.indent);

                self.lines.push(line.chars().skip(kept).collect());
            }

            return;
        }

        if let Some(fence) = opening_fence(content) {
            self.lines.push(format!("{fence}{FENCE_LANGUAGE}"));
            self.code = Some(CodeBlock { fence, indent });

            return;
        }

        self.read_text(content, indent);
    }

    fn read_text(&mut self, content: &str, indent: usize) {
        let words: Vec<&str> = content.split(' ').filter(|word| !word.is_empty()).collect();
        let text = escaped(&words.join(" "));
        let follows_text = self.lines.last().is_some_and(|line| !line.is_empty());

        if text.is_empty() {
            self.lines.push(text);

            return;
        }

        if is_list_item(&words) {
            self.is_in_list = true;
        } else if self.is_in_list && follows_text {
            // Clippy asks for the exact indentation of a list item's next lines: one line has none.
            if let Some(item) = self.lines.last_mut() {
                item.push(' ');
                item.push_str(&text);
            }

            return;
        } else if indent == 0 {
            self.is_in_list = false;
        }

        self.lines
            .push(format!("{}{text}", " ".repeat(indent.min(MAX_INDENT))));
    }

    fn finish(mut self) -> Vec<String> {
        if let Some(code) = self.code.take() {
            self.lines.push(code.fence);
        }

        self.lines
    }
}

/// The fence `content` opens a code block with.
fn opening_fence(content: &str) -> Option<String> {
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

fn is_list_item(words: &[&str]) -> bool {
    let Some(marker) = words.first() else {
        return false;
    };
    let number = marker
        .strip_suffix('.')
        .or_else(|| marker.strip_suffix(')'));

    matches!(*marker, "-" | "*" | "+")
        || number.is_some_and(|number| {
            !number.is_empty() && number.chars().all(|digit| digit.is_ascii_digit())
        })
}

/// `text` with each URL a link, and without any other link or HTML; a code span is left as it is.
fn escaped(text: &str) -> String {
    let mut written = String::new();
    let mut rest = text;

    while let Some(character) = rest.chars().next() {
        if let Some(url) = url(rest) {
            written.push('<');
            written.push_str(url);
            written.push('>');
            rest = rest.get(url.len()..).unwrap_or_default();

            continue;
        }

        let taken = match character {
            '`' => {
                let span = code_span(rest);

                written.push_str(span.unwrap_or("\\`"));

                span.map_or(1, str::len)
            }
            '\\' => {
                // An escape the text already holds is copied whole.
                let escaped_length = rest
                    .chars()
                    .nth(1)
                    .filter(char::is_ascii_punctuation)
                    .map_or(1, |_| 2);

                written.extend(rest.chars().take(escaped_length));

                escaped_length
            }
            '[' | ']' | '<' | '>' => {
                written.push('\\');
                written.push(character);

                1
            }
            _ => {
                written.push(character);

                character.len_utf8()
            }
        };

        rest = rest.get(taken..).unwrap_or_default();
    }

    written
}

/// The code span `text` starts with, up to a run of as many backticks.
fn code_span(text: &str) -> Option<&str> {
    let inner = text.trim_start_matches('`');
    let width = text.len() - inner.len();
    let mut offset = width;

    while let Some(start) = text.get(offset..)?.find('`') {
        let run_start = offset + start;
        let run = text.get(run_start..)?;
        let run_width = run.len() - run.trim_start_matches('`').len();

        offset = run_start + run_width;

        if run_width == width {
            return text.get(..offset);
        }
    }

    None
}

/// The URL `text` starts with, without the punctuation that ends its sentence.
fn url(text: &str) -> Option<&str> {
    let scheme = URL_SCHEMES
        .iter()
        .find(|scheme| text.starts_with(**scheme))?;
    let end = text
        .find([' ', '<', '>', '(', ')', '[', ']', '"', '`', '\\'])
        .unwrap_or(text.len());
    let url = text
        .get(..end)?
        .trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', '_']);

    (url.len() > scheme.len()).then_some(url)
}

/// `line` with its tabs as spaces, and each character that does not show as its escape: the compiler refuses one that
/// changes the direction of the text.
fn visible(line: &str) -> String {
    let mut shown = String::new();

    for character in line.chars() {
        match character {
            '\t' => shown.push_str(TAB),
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
                shown.extend(character.escape_unicode());
            }
            _ if character.is_control() => shown.extend(character.escape_unicode()),
            _ => shown.push(character),
        }
    }

    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comment_of(description: &str) -> String {
        doc_comment(&Docs {
            summary: None,
            description: Some(description.to_owned()),
        })
        .join("\n")
    }

    #[test]
    fn a_text_has_no_link_to_an_item_and_no_html() {
        assert_eq!(
            comment_of("A [Task] is `ids[0]`, \\[kept\\], <b>or</b> an open ` here."),
            r"/// A \[Task\] is `ids[0]`, \[kept\], \<b\>or\</b\> an open \` here."
        );
        assert_eq!(
            comment_of("See https://example.test/a?b=1."),
            "/// See <https://example.test/a?b=1>."
        );
    }

    #[test]
    fn a_code_block_is_never_a_rust_example() {
        assert_eq!(
            comment_of("Send:\n\n    not code\n\n```rust\nlet a = [1];\n"),
            "/// Send:\n///\n///    not code\n///\n/// ```text\n/// let a = [1];\n/// ```"
        );
    }

    #[test]
    fn a_list_item_takes_one_line() {
        assert_eq!(
            comment_of("- one\ngoes on\n      and on\n- two\n\nAfter\nthe list."),
            "/// - one goes on and on\n/// - two\n///\n/// After\n/// the list."
        );
    }

    #[test]
    fn a_character_that_does_not_show_is_written_as_its_escape() {
        assert_eq!(comment_of("a\u{202e}b\rc"), "/// a\\u{202e}b\n/// c");
    }
}
