//! The doc comment of a contract's docs, as `gofmt` leaves it.
//!
//! `gofmt` reads a doc comment with `go/doc/comment` and writes it again. The contract's docs are Markdown, so each
//! block is written in the form that reader gives back unchanged.

use std::mem;

use seampact_code_model::doc_text;
use seampact_ir::Docs;

use crate::go_literal::unicode_escape;

const DEPRECATED_LINE: &str = "Deprecated.";
/// What starts the paragraph that makes `staticcheck` report each use, those of the generated code included.
const DEPRECATION_NOTICE: &str = "Deprecated: ";
/// What starts a build constraint in the old form.
const BUILD_CONSTRAINT: &str = "+build";
const TAB: &str = "    ";
/// The indentation Markdown reads as a code block.
const CODE_INDENT: usize = 4;
/// The fewest characters of a code fence.
const MIN_FENCE: usize = 3;
/// The deepest level of a heading.
const MAX_HEADING_LEVEL: usize = 6;
/// The characters no title holds for `go/doc/comment` (`isOldHeading`).
const NEVER_IN_A_TITLE: &str = ";:!?+*/=[]{}_^°&§~%#@<\">\\";

/// The `//` lines of `docs`; none without text.
#[must_use]
pub fn doc_comment(docs: &Docs) -> Vec<String> {
    written(blocks_of(docs))
}

/// The `//` lines of a declaration: the `sentence` that starts with its name, its `docs`, then a last line when the
/// contract deprecates it.
///
/// Not the paragraph `Deprecated: `, which would warn inside the generated code.
#[must_use]
pub fn declaration_comment(sentence: &str, docs: &Docs, deprecated: Option<bool>) -> Vec<String> {
    let mut blocks = vec![Block::Paragraph(vec![sentence.to_owned()])];

    blocks.extend(blocks_of(docs));

    if deprecated == Some(true) {
        blocks.push(Block::Paragraph(vec![DEPRECATED_LINE.to_owned()]));
    }

    written(blocks)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Block {
    Paragraph(Vec<String>),
    Heading(String),
    Code(Vec<String>),
    List(Vec<ListLine>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ListLine {
    Item { marker: Marker, text: String },
    Continuation(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Marker {
    Bullet,
    Number(String),
}

/// An open code fence, and the indentation its lines share.
struct Fence {
    text: String,
    indent: usize,
}

#[derive(Default)]
struct MarkdownReader {
    blocks: Vec<Block>,
    fence: Option<Fence>,
    /// Whether the last line cannot go on: it was blank, a heading or the end of a code block.
    is_closed: bool,
}

fn blocks_of(docs: &Docs) -> Vec<Block> {
    let Some(text) = doc_text(docs) else {
        return Vec::new();
    };
    let mut reader = MarkdownReader {
        is_closed: true,
        ..MarkdownReader::default()
    };

    for line in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        reader.read(&visible(line));
    }

    reader.blocks
}

impl MarkdownReader {
    fn read(&mut self, line: &str) {
        let content = line.trim();
        let indent = indent_of(line);

        if let Some(fence) = &self.fence {
            let is_end =
                content.starts_with(&fence.text) && content.trim_matches(['`', '~']).is_empty();

            if is_end {
                self.fence = None;
                self.is_closed = true;
            } else {
                let kept = without_indent(line, fence.indent);

                self.push_code(kept);
            }

            return;
        }

        if let Some(text) = opening_fence(content) {
            self.open_code();
            self.fence = Some(Fence { text, indent });

            return;
        }

        if content.is_empty() {
            self.is_closed = true;

            return;
        }

        let follows_closed = mem::replace(&mut self.is_closed, false);

        self.read_text(line, content, indent, follows_closed);
    }

    fn read_text(&mut self, line: &str, content: &str, indent: usize, follows_closed: bool) {
        let is_in_list =
            matches!(self.blocks.last(), Some(Block::List(_))) && (!follows_closed || indent > 0);
        let is_after_code = matches!(self.blocks.last(), Some(Block::Code(_)));

        if indent >= CODE_INDENT && !is_in_list && (follows_closed || is_after_code) {
            if follows_closed {
                self.open_code();
            }

            self.push_code(without_indent(line, CODE_INDENT));

            return;
        }

        if let Some(title) = heading(content) {
            self.blocks.push(Block::Heading(title.to_owned()));
            self.is_closed = true;

            return;
        }

        if let Some((marker, text)) = list_item(content) {
            // Inside a paragraph, another number is the end of a sentence that starts the line.
            let is_item = is_in_list
                || follows_closed
                || marker == Marker::Bullet
                || marker == Marker::Number("1".to_owned());

            if is_item {
                self.push_list_line(ListLine::Item {
                    marker,
                    text: text.to_owned(),
                });

                return;
            }
        }

        if is_in_list {
            self.push_list_line(ListLine::Continuation(content.to_owned()));

            return;
        }

        match self.blocks.last_mut() {
            Some(Block::Paragraph(lines)) if !follows_closed => lines.push(content.to_owned()),
            _ => self.blocks.push(Block::Paragraph(vec![content.to_owned()])),
        }
    }

    /// Starts a code block. `go/doc/comment` reads two that follow each other as one, with an empty line between them.
    fn open_code(&mut self) {
        if let Some(Block::Code(lines)) = self.blocks.last_mut() {
            lines.push(String::new());
        } else {
            self.blocks.push(Block::Code(Vec::new()));
        }
    }

    fn push_code(&mut self, line: String) {
        if let Some(Block::Code(lines)) = self.blocks.last_mut() {
            lines.push(line);
        }
    }

    /// Adds a line to the last list, which `go/doc/comment` never tells from another one below it.
    fn push_list_line(&mut self, line: ListLine) {
        if let Some(Block::List(lines)) = self.blocks.last_mut() {
            lines.push(line);
        } else {
            self.blocks.push(Block::List(vec![line]));
        }
    }
}

/// The number of spaces `line` starts with.
fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// `line` without its first `indent` spaces, nor what `gofmt` removes at its end.
fn without_indent(line: &str, indent: usize) -> String {
    line.chars()
        .skip(indent.min(indent_of(line)))
        .collect::<String>()
        .trim_end()
        .to_owned()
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

/// The text of the heading `content` is, of any level: Go has only one.
fn heading(content: &str) -> Option<&str> {
    let text = content.trim_start_matches('#');
    let level = content.len() - text.len();
    let is_heading = (1..=MAX_HEADING_LEVEL).contains(&level) && text.starts_with(' ');
    let title = text.trim_end_matches('#').trim();

    (is_heading && !title.is_empty()).then_some(title)
}

/// The marker and the text of the list item `content` is, as `listMarker` of `go/doc/comment` reads it.
fn list_item(content: &str) -> Option<(Marker, &str)> {
    let (marker, text) = content.split_once(' ')?;
    let number = marker
        .strip_suffix('.')
        .or_else(|| marker.strip_suffix(')'))
        .filter(|number| !number.is_empty() && number.chars().all(|digit| digit.is_ascii_digit()));
    let marker = match number {
        Some(number) => Marker::Number(number.to_owned()),
        None if matches!(marker, "-" | "*" | "+" | "•") => Marker::Bullet,
        None => return None,
    };
    let text = text.trim_start();

    (!text.is_empty()).then_some((marker, text))
}

/// The `//` lines of `blocks`, with an empty one between two of them.
fn written(blocks: Vec<Block>) -> Vec<String> {
    let blocks = without_lists_beside_code(without_empty_code(blocks));
    let mut comment: Vec<String> = Vec::new();

    for (index, block) in blocks.iter().enumerate() {
        if index > 0 {
            comment.push("//".to_owned());
        }

        let is_followed_by_text = matches!(
            blocks.get(index + 1),
            Some(Block::Paragraph(_) | Block::Heading(_))
        );
        let lines = match block {
            Block::Paragraph(lines) => paragraph_lines(lines, index > 0 && is_followed_by_text),
            Block::Heading(title) => vec![format!("// # {}", plain_text(title))],
            Block::Code(lines) => code_lines(lines),
            Block::List(lines) => list_lines(lines),
        };

        comment.extend(lines.iter().map(|line| without_build_constraint(line)));
    }

    comment
}

/// `blocks` without the empty code blocks. The lists one of them stood between become one, as Go would read them.
fn without_empty_code(blocks: Vec<Block>) -> Vec<Block> {
    let mut kept: Vec<Block> = Vec::with_capacity(blocks.len());

    for block in blocks {
        match (kept.last_mut(), block) {
            (_, Block::Code(lines)) if lines.iter().all(String::is_empty) => {}
            (Some(Block::List(above)), Block::List(lines)) => above.extend(lines),
            (_, block) => kept.push(block),
        }
    }

    kept
}

/// `blocks` with each list beside a code block as a paragraph: Go reads the two as one block.
fn without_lists_beside_code(blocks: Vec<Block>) -> Vec<Block> {
    let is_code: Vec<bool> = blocks
        .iter()
        .map(|block| matches!(block, Block::Code(_)))
        .collect();

    blocks
        .into_iter()
        .enumerate()
        .map(|(index, block)| {
            let is_beside_code = is_code
                .iter()
                .skip(index.saturating_sub(1))
                .take(if index == 0 { 2 } else { 3 })
                .any(|is_code| *is_code);

            match block {
                Block::List(lines) if is_beside_code => {
                    Block::Paragraph(lines.iter().map(list_line).collect())
                }
                _ => block,
            }
        })
        .collect()
}

/// `line` with the start of a build constraint quoted: `gofmt` moves such a line to the top of the file, wherever it is.
fn without_build_constraint(line: &str) -> String {
    let is_constraint = line
        .strip_prefix("//")
        .and_then(|text| text.trim_start().strip_prefix(BUILD_CONSTRAINT))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));

    if is_constraint {
        line.replacen(BUILD_CONSTRAINT, &format!("`{BUILD_CONSTRAINT}`"), 1)
    } else {
        line.to_owned()
    }
}

fn paragraph_lines(lines: &[String], is_between_texts: bool) -> Vec<String> {
    let mut texts: Vec<String> = lines.iter().map(|line| plain_text(line)).collect();

    if let Some(first) = texts.first_mut()
        && let Some(reason) = first.strip_prefix(DEPRECATION_NOTICE)
    {
        *first = format!("{DEPRECATED_LINE} {reason}");
    }

    // A full stop keeps the sentence from becoming a heading.
    if is_between_texts
        && let [text] = texts.as_mut_slice()
        && reads_as_title(text)
    {
        text.push('.');
    }

    texts.iter().map(|text| format!("// {text}")).collect()
}

/// Whether `go/doc/comment` reads a paragraph of this one line, between two others, as a heading.
fn reads_as_title(text: &str) -> bool {
    text.starts_with(char::is_uppercase)
        && text.ends_with(char::is_alphanumeric)
        && !text.contains(". ")
        && !text.contains(|character| NEVER_IN_A_TITLE.contains(character))
}

fn code_lines(lines: &[String]) -> Vec<String> {
    let start = lines
        .iter()
        .position(|line| !line.is_empty())
        .unwrap_or_default();
    let end = lines
        .iter()
        .rposition(|line| !line.is_empty())
        .map_or(start, |last| last + 1);
    let code = lines.get(start..end).unwrap_or_default();
    let shared_indent = code
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| indent_of(line))
        .min()
        .unwrap_or_default();
    let mut code: Vec<String> = code
        .iter()
        .map(|line| without_indent(line, shared_indent))
        .collect();

    // Go reads the block as a list when its first line is an item, as in YAML: the fence is then kept.
    if code
        .first()
        .is_some_and(|line| list_item(line.trim()).is_some())
    {
        let fence = "`".repeat(MIN_FENCE);

        code.insert(0, fence.clone());
        code.push(fence);
    }

    code.iter()
        .map(|line| {
            if line.is_empty() {
                "//".to_owned()
            } else {
                format!("//\t{line}")
            }
        })
        .collect()
}

/// The lines of a list. Go reads an item of the other kind than the first one as the text of the item above, so it
/// stands below that text.
fn list_lines(lines: &[ListLine]) -> Vec<String> {
    let is_bulleted = matches!(
        lines.first(),
        Some(ListLine::Item {
            marker: Marker::Bullet,
            ..
        })
    );

    lines
        .iter()
        .map(|line| {
            let indent = match line {
                ListLine::Item {
                    marker: Marker::Bullet,
                    ..
                } if is_bulleted => "  ",
                ListLine::Item {
                    marker: Marker::Number(_),
                    ..
                } if !is_bulleted => " ",
                ListLine::Item { .. } | ListLine::Continuation(_) => TAB,
            };

            format!("// {indent}{}", list_line(line))
        })
        .collect()
}

fn list_line(line: &ListLine) -> String {
    match line {
        ListLine::Item {
            marker: Marker::Bullet,
            text,
        } => format!("- {}", plain_text(text)),
        ListLine::Item {
            marker: Marker::Number(number),
            text,
        } => format!("{number}. {}", plain_text(text)),
        ListLine::Continuation(text) => plain_text(text),
    }
}

/// `text` without what `gofmt` would write in another way: doubled quotes, which it turns into curly ones, and the
/// definition of a link, which it moves to the end of the comment.
fn plain_text(text: &str) -> String {
    let mut plain = String::new();

    for character in text.replace("''", "\"\"").chars() {
        if character != '`' || !plain.ends_with('`') {
            plain.push(character);
        }
    }

    match plain
        .strip_prefix('[')
        .and_then(|definition| definition.split_once("]: "))
    {
        Some((name, url)) if url.contains("://") => format!("{name}: {url}"),
        _ => plain,
    }
}

/// `line` with its tabs as spaces, and each character that does not show, or that Go refuses, as its escape.
fn visible(line: &str) -> String {
    let mut shown = String::new();

    for character in line.chars() {
        match character {
            '\t' => shown.push_str(TAB),
            '\u{feff}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
                shown.push_str(&unicode_escape(character));
            }
            _ if character.is_control() => shown.push_str(&unicode_escape(character)),
            _ => shown.push(character),
        }
    }

    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn docs(description: &str) -> Docs {
        Docs {
            summary: None,
            description: Some(description.to_owned()),
        }
    }

    fn comment_of(description: &str) -> String {
        doc_comment(&docs(description)).join("\n")
    }

    #[test]
    fn a_declaration_starts_with_its_name_and_never_warns() {
        assert_eq!(
            declaration_comment(
                "Task is the schema Task.",
                &docs("Deprecated: use Job"),
                Some(true)
            ),
            [
                "// Task is the schema Task.",
                "//",
                "// Deprecated. use Job",
                "//",
                "// Deprecated.",
            ]
        );
    }

    #[test]
    fn a_sentence_between_two_others_is_no_heading() {
        assert_eq!(
            comment_of("One\n\nTwo\n\n## Three ##\n\nFour"),
            "// One\n//\n// Two.\n//\n// # Three\n//\n// Four"
        );
    }

    #[test]
    fn a_list_is_flat_and_keeps_every_item() {
        assert_eq!(
            comment_of(
                "Either\n- one\ngoes on\n\n  and on\n    1) nested\n* two\n\nAfter\n2024. The end"
            ),
            "// Either\n//\n//   - one\n//     goes on\n//     and on\n//     1. nested\n//   - two\n//\n// After\n// 2024. The end"
        );
        assert_eq!(comment_of("3. c\n4. d"), "//  3. c\n//  4. d");
    }

    #[test]
    fn a_code_block_is_indented_and_apart_from_a_list() {
        assert_eq!(
            comment_of("```json\n  {\n    a\n\n  }\n```\n- one\n\ntext\n\n    more()"),
            "//\t{\n//\t  a\n//\n//\t}\n//\n// - one\n//\n// text\n//\n//\tmore()"
        );
        assert_eq!(
            comment_of("~~~\n- run: a\n"),
            "//\t```\n//\t- run: a\n//\t```"
        );
        assert_eq!(comment_of("```\n```"), "");
        assert_eq!(comment_of("- a\n```\n```\n- b"), "//   - a\n//   - b");
    }

    #[test]
    fn a_text_holds_nothing_gofmt_would_write_in_another_way() {
        assert_eq!(
            comment_of("The ``code`` or '' here\n\n[a]: https://example.test"),
            "// The `code` or \"\" here\n//\n// a: https://example.test"
        );
        assert_eq!(comment_of("a\u{202e}b\rc\td"), "// a\\u202eb\n// c    d");
        assert_eq!(comment_of("A\n+build linux"), "// A\n// `+build` linux");
    }
}
