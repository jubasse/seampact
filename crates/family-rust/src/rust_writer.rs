//! The text of a Rust file, laid out as `rustfmt` leaves it under its default configuration.

const INDENT: &str = "    ";
/// The longest line `rustfmt` writes (`max_width`).
const LINE_WIDTH: usize = 100;
/// The widest arguments of an attribute `rustfmt` keeps on one line (`attr_fn_like_width`).
const ATTRIBUTE_WIDTH: usize = 70;
/// The widest arguments of a call `rustfmt` keeps on one line (`fn_call_width`).
const CALL_WIDTH: usize = 60;

/// Writes a Rust file line by line, at the current depth.
#[derive(Debug, Clone, Default)]
pub struct RustWriter {
    text: String,
    depth: usize,
}

/// What follows the last item of a list that takes one line per item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastItem {
    WithComma,
    Bare,
}

impl RustWriter {
    /// An empty file.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes one line.
    pub fn line(&mut self, line: &str) {
        for _ in 0..self.depth {
            self.text.push_str(INDENT);
        }

        self.text.push_str(line);
        self.text.push('\n');
    }

    /// Writes each of `lines`.
    pub fn lines(&mut self, lines: &[String]) {
        for line in lines {
            self.line(line);
        }
    }

    /// Writes an empty line, unless the file has no text yet.
    pub fn blank_line(&mut self) {
        if !self.text.is_empty() {
            self.text.push('\n');
        }
    }

    /// Writes `header {`, then `body` one level deeper, then `}`; `header {}` for an empty body.
    pub fn block(&mut self, header: &str, body: impl FnOnce(&mut Self)) {
        let mut inner = Self {
            text: String::new(),
            depth: self.depth + 1,
        };

        body(&mut inner);

        if inner.text.is_empty() {
            self.line(&format!("{header} {{}}"));

            return;
        }

        self.line(&format!("{header} {{"));
        self.text.push_str(&inner.text);
        self.line("}");
    }

    /// Writes `body` one level deeper.
    pub fn indented(&mut self, body: impl FnOnce(&mut Self)) {
        self.depth += 1;
        body(self);
        self.depth -= 1;
    }

    /// Writes the attribute `#[name(arguments)]`; nothing without arguments.
    pub fn attribute(&mut self, name: &str, arguments: &[String]) {
        if !arguments.is_empty() {
            self.list(
                &format!("#[{name}("),
                arguments,
                ")]",
                ATTRIBUTE_WIDTH,
                LastItem::Bare,
            );
        }
    }

    /// Writes a call, whose `opening` ends with its parenthesis and whose `closing` starts with it.
    pub fn call(&mut self, opening: &str, arguments: &[String], closing: &str) {
        self.list(opening, arguments, closing, CALL_WIDTH, LastItem::WithComma);
    }

    /// Writes the public field `name` of a struct.
    pub fn field(&mut self, name: &str, type_text: &str) {
        let field = format!("pub {name}: {type_text},");

        if self.fits(&field) {
            self.line(&field);

            return;
        }

        self.line(&format!("pub {name}:"));
        self.indented(|inner| inner.line(&format!("{type_text},")));
    }

    /// The text of the file.
    #[must_use]
    pub fn finish(self) -> String {
        self.text
    }

    fn list(
        &mut self,
        opening: &str,
        items: &[String],
        closing: &str,
        width: usize,
        last_item: LastItem,
    ) {
        let on_one_line = items.join(", ");
        let line = format!("{opening}{on_one_line}{closing}");

        if on_one_line.chars().count() <= width && self.fits(&line) {
            self.line(&line);

            return;
        }

        self.line(opening);
        self.indented(|inner| {
            for (index, item) in items.iter().enumerate() {
                let is_last = index + 1 == items.len();
                let comma = if is_last && last_item == LastItem::Bare {
                    ""
                } else {
                    ","
                };

                inner.line(&format!("{item}{comma}"));
            }
        });
        self.line(closing);
    }

    fn fits(&self, line: &str) -> bool {
        self.depth * INDENT.len() + line.chars().count() <= LINE_WIDTH
    }
}

/// `text` as a Rust string literal. A character that does not show, such as a change of the text's direction, is
/// written as its escape.
#[must_use]
pub fn string_literal(text: &str) -> String {
    let mut literal = String::from('"');

    for character in text.chars() {
        match character {
            // `escape_debug` escapes it too, for a character literal.
            '\'' => literal.push(character),
            _ => literal.extend(character.escape_debug()),
        }
    }

    literal.push('"');

    literal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_escapes_what_ends_it_and_what_does_not_show() {
        assert_eq!(string_literal(r#"a"b\c'd"#), r#""a\"b\\c'd""#);
        assert_eq!(string_literal("é\n\u{202e}"), r#""é\n\u{202e}""#);
    }

    #[test]
    fn an_empty_block_takes_one_line() {
        let mut writer = RustWriter::new();

        writer.block("pub struct Empty", |_| {});

        assert_eq!(writer.finish(), "pub struct Empty {}\n");
    }
}
