//! The declarations of a Go file, laid out as `gofmt` and `gofumpt` leave them.

use crate::aligned_rows::{Row, aligned_rows};
use crate::go_value::indented_text;

/// Writes Go declarations line by line, at the current depth.
#[derive(Debug, Clone, Default)]
pub struct GoWriter {
    text: String,
    depth: usize,
}

/// A field of a struct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoField {
    /// The `//` lines above it.
    pub comment: Vec<String>,
    /// Its name; none for an embedded type.
    pub name: Option<String>,
    /// Its type, on one line.
    pub type_text: String,
    /// The literal of its tag.
    pub tag: Option<String>,
}

/// A constant of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoConstant {
    /// The `//` lines above it.
    pub comment: Vec<String>,
    /// Its name.
    pub name: String,
    /// Its type.
    pub type_text: String,
    /// Its value, on one line.
    pub value: String,
}

impl GoWriter {
    /// An empty text.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes `line`, or each line of a value of several lines.
    pub fn line(&mut self, line: &str) {
        self.text.push_str(&indented_text(line, self.depth));
        self.text.push('\n');
    }

    /// Writes each of `lines`.
    pub fn lines(&mut self, lines: &[String]) {
        for line in lines {
            self.line(line);
        }
    }

    /// Writes an empty line, unless the text or the block is empty or already ends with one.
    pub fn blank_line(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with("\n\n") {
            self.text.push('\n');
        }
    }

    /// Writes `header {`, then `body` one level deeper, then `}`; `header {}` for an empty body.
    pub fn block(&mut self, header: &str, body: impl FnOnce(&mut Self)) {
        let body = written_at(self.depth + 1, body);

        if body.is_empty() {
            let is_type = header.ends_with(" struct") || header.ends_with(" interface");
            let space = if is_type { "" } else { " " };

            self.line(&format!("{header}{space}{{}}"));

            return;
        }

        self.line(&format!("{header} {{"));
        self.text.push_str(&body);
        self.line("}");
    }

    /// Writes the `header` of a `switch`, whose `cases` stand at its own depth.
    pub fn switch(&mut self, header: &str, cases: impl FnOnce(&mut Self)) {
        let cases = written_at(self.depth, cases);

        self.line(&format!("{header} {{"));
        self.text.push_str(&cases);
        self.line("}");
    }

    /// Writes a case of a `switch` from its `label` (`case value` or `default`).
    pub fn case(&mut self, label: &str, body: impl FnOnce(&mut Self)) {
        let body = written_at(self.depth + 1, body);

        self.line(&format!("{label}:"));
        self.text.push_str(&body);
    }

    /// Writes the struct type `name`, without its comment.
    pub fn structure(&mut self, name: &str, fields: &[GoField]) {
        let rows = fields.iter().flat_map(field_rows).collect();

        self.block(&format!("type {name} struct"), |body| {
            body.lines(&aligned_rows(rows));
        });
    }

    /// Writes a group of constants; nothing without any.
    pub fn constants(&mut self, constants: &[GoConstant]) {
        if constants.is_empty() {
            return;
        }

        let rows = constants.iter().flat_map(constant_rows).collect();

        self.line("const (");
        self.depth += 1;
        self.lines(&aligned_rows(rows));
        self.depth -= 1;
        self.line(")");
    }

    /// The text written so far.
    #[must_use]
    pub fn finish(self) -> String {
        self.text
    }
}

/// What `body` writes at `depth`.
fn written_at(depth: usize, body: impl FnOnce(&mut GoWriter)) -> String {
    let mut inner = GoWriter {
        text: String::new(),
        depth,
    };

    body(&mut inner);

    inner.text
}

fn field_rows(field: &GoField) -> Vec<Row> {
    let cells = [
        field.name.clone(),
        Some(field.type_text.clone()),
        field.tag.clone(),
    ];

    rows_below_comment(&field.comment, cells.into_iter().flatten().collect())
}

fn constant_rows(constant: &GoConstant) -> Vec<Row> {
    let cells = vec![
        constant.name.clone(),
        constant.type_text.clone(),
        format!("= {}", constant.value),
    ];

    rows_below_comment(&constant.comment, cells)
}

fn rows_below_comment(comment: &[String], cells: Row) -> Vec<Row> {
    comment
        .iter()
        .map(|line| vec![line.clone()])
        .chain([cells])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_block_takes_one_line() {
        let mut writer = GoWriter::new();

        writer.structure("Empty", &[]);
        writer.block("func (Empty) mark()", |_| {});

        assert_eq!(
            writer.finish(),
            "type Empty struct{}\nfunc (Empty) mark() {}\n"
        );
    }

    #[test]
    fn a_blank_line_never_opens_a_block_nor_follows_another() {
        let mut writer = GoWriter::new();

        writer.blank_line();
        writer.block("func f()", |body| {
            body.blank_line();
            body.line("a()");
            body.blank_line();
            body.blank_line();
            body.line("b()");
        });

        assert_eq!(writer.finish(), "func f() {\n\ta()\n\n\tb()\n}\n");
    }
}
