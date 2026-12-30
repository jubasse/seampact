//! The text of a Rust file, laid out as `rustfmt` leaves it under its default configuration.

/// One level of indentation.
pub(crate) const INDENT: &str = "    ";
/// The longest line `rustfmt` writes (`max_width`).
pub(crate) const LINE_WIDTH: usize = 100;
/// The widest arguments of an attribute `rustfmt` keeps on one line (`attr_fn_like_width`).
const ATTRIBUTE_WIDTH: usize = 70;
/// The widest arguments of a call `rustfmt` keeps on one line (`fn_call_width`).
pub(crate) const CALL_WIDTH: usize = 60;
/// The widest array `rustfmt` keeps on one line (`array_width`).
const ARRAY_WIDTH: usize = 60;
/// The widest items of an array that `rustfmt` writes several to a line (`short_array_element_width_threshold`).
const SHORT_ITEM_WIDTH: usize = 10;
/// The widest fields of a struct value `rustfmt` keeps on one line (`struct_lit_width`).
pub const STRUCT_VALUE_WIDTH: usize = 18;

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
        if line.is_empty() {
            self.text.push('\n');

            return;
        }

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
        self.block_with_end(header, body, "}");
    }

    /// Writes a block that ends with `end` instead of `}`.
    pub(crate) fn block_with_end(&mut self, header: &str, body: impl FnOnce(&mut Self), end: &str) {
        let mut inner = Self {
            text: String::new(),
            depth: self.depth + 1,
        };

        body(&mut inner);

        if inner.text.is_empty() {
            self.line(&format!("{header} {{{end}"));

            return;
        }

        self.line(&format!("{header} {{"));
        self.text.push_str(&inner.text);
        self.line(end);
    }

    /// Writes a `static` the modules beside this one read: `write_value` gets what stands before the value.
    pub(crate) fn declaration(
        &mut self,
        name: &str,
        type_name: &str,
        write_value: impl FnOnce(&mut Self, &str),
    ) {
        let head = format!("pub(super) static {name}: {type_name} =");

        if self.fits(&head) {
            write_value(self, &head);

            return;
        }

        // `rustfmt` moves the type below the name, and the lines of the value keep their place.
        self.line(&format!("pub(super) static {name}:"));
        write_value(self, &format!("    {type_name} ="));
    }

    /// Writes a declaration of the type `type_name<argument>`, whose argument `rustfmt` moves to its own line first.
    pub(crate) fn generic_declaration(
        &mut self,
        name: &str,
        type_name: &str,
        argument: &str,
        write_value: impl FnOnce(&mut Self, &str),
    ) {
        let on_one_line = format!("{type_name}<{argument}>");
        // `rustfmt` keeps one column free after the bracket.
        let opening_and_column = format!("pub(super) static {name}: {type_name}< ");
        let head = format!("pub(super) static {name}: {on_one_line} =");

        if self.fits(&head) || !self.fits(&opening_and_column) {
            self.declaration(name, &on_one_line, write_value);

            return;
        }

        self.line(opening_and_column.trim_end());
        self.indented(|below| below.line(&format!("{argument},")));
        write_value(self, "> =");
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
        let width = call_width(arguments);

        self.list(opening, arguments, closing, width, LastItem::WithComma);
    }

    /// Writes a type and its arguments, whose `opening` ends with `<` and whose `closing` starts with `>`.
    pub(crate) fn type_arguments(&mut self, opening: &str, arguments: &[String], closing: &str) {
        self.list(opening, arguments, closing, LINE_WIDTH, LastItem::WithComma);
    }

    /// Writes the signature of a function, whose `opening` ends with its parenthesis and whose `closing` starts with it.
    pub fn signature(&mut self, opening: &str, parameters: &[String], closing: &str) {
        self.list(
            opening,
            parameters,
            closing,
            LINE_WIDTH,
            LastItem::WithComma,
        );
    }

    /// Writes the end of a method of a trait, from its closing parenthesis: a future of `answer<arguments>`.
    pub(crate) fn future_answer(&mut self, answer: &str, arguments: &[String]) {
        let output = format!(
            ") -> impl Future<Output = {answer}<{}>",
            arguments.join(", ")
        );
        let ending = format!("{output}>");

        // `rustfmt` does not count the bound that follows.
        if self.fits(&ending) {
            self.line(&format!("{ending} + Send;"));

            return;
        }

        // Nor the last bracket, but it then moves the bound.
        if self.fits(&output) {
            self.line(&ending);
            self.line("+ Send;");

            return;
        }

        self.line(") -> impl Future<");
        self.indented(|inner| {
            inner.type_arguments(&format!("Output = {answer}<"), arguments, ">,");
        });
        self.line("> + Send;");
    }

    /// Writes the block of an item with type parameters. `body` writes something.
    pub(crate) fn generic_block(
        &mut self,
        head: &str,
        parameters: &[String],
        body: impl FnOnce(&mut Self),
    ) {
        let opening = format!("{head}<");
        let one_line = format!("{opening}{}>", parameters.join(", "));

        if self.fits(&one_line) && !self.fits(&format!("{one_line} {{")) {
            self.line(&one_line);
            self.line("{");
        } else {
            self.type_arguments(&opening, parameters, "> {");
        }

        self.indented(body);
        self.line("}");
    }

    /// Writes `head`, then a call, on the line below when its opening does not fit beside `head`.
    pub fn call_after(&mut self, head: &str, opening: &str, arguments: &[String], closing: &str) {
        let written = arguments.join(", ");
        let is_one_line = written.chars().count() <= call_width(arguments);
        let beside_head = if is_one_line {
            format!("{head} {opening}{written}{closing}")
        } else {
            format!("{head} {opening}")
        };

        if self.fits(&beside_head) {
            self.call(&format!("{head} {opening}"), arguments, closing);

            return;
        }

        self.line(head);
        self.indented(|inner| inner.call(opening, arguments, closing));
    }

    /// Writes `head`, then a call whose `opening` ends with its parenthesis and whose answer is awaited.
    pub fn awaited_call_after(&mut self, head: &str, opening: &str, arguments: &[String]) {
        let written = arguments.join(", ");
        let call = format!("{opening}{written})");
        let beside_head = format!("{head} {call}.await;");
        let is_one_line = written.chars().count() <= call_width(arguments);

        if is_one_line && self.fits(&beside_head) {
            self.line(&beside_head);

            return;
        }

        let mut fits_below = false;

        // `rustfmt` keeps one column free after a call it separates from its `.await`.
        self.indented(|inner| fits_below = is_one_line && inner.fits(&format!("{call};")));

        if fits_below {
            self.line(head);
            self.indented(|inner| {
                let on_one_line = format!("{call}.await;");

                if inner.fits(&on_one_line) {
                    inner.line(&on_one_line);
                } else {
                    inner.line(&call);
                    inner.indented(|chain| chain.line(".await;"));
                }
            });

            return;
        }

        self.call_after(head, opening, arguments, ")");
        self.line(".await;");
    }

    /// Writes an arm of a `match` whose value is a call, in a block when both do not fit on one line.
    pub(crate) fn arm(
        &mut self,
        pattern: &str,
        opening: &str,
        arguments: &[String],
        closing: &str,
    ) {
        let written = arguments.join(", ");
        let is_one_line = written.chars().count() <= call_width(arguments);
        let beside_pattern = if is_one_line {
            format!("{pattern} => {opening}{written}{closing},")
        } else {
            // `rustfmt` keeps one column free after the opening.
            format!("{pattern} => {opening},")
        };

        if self.fits(&beside_pattern) {
            let opening = format!("{pattern} => {opening}");

            self.call(&opening, arguments, &format!("{closing},"));

            return;
        }

        self.block(&format!("{pattern} =>"), |body| {
            body.call(opening, arguments, closing);
        });
    }

    /// Writes a call whose only argument is the array `items`, borrowed.
    pub(crate) fn call_of_array(&mut self, opening: &str, items: &[String], closing: &str) {
        let array = format!("&[{}]", items.join(", "));

        if array.chars().count() <= CALL_WIDTH {
            self.line(&format!("{opening}{array}{closing}"));

            return;
        }

        self.line(&format!("{opening}&["));
        self.indented(|inner| inner.array_items(items));
        self.line(&format!("]{closing}"));
    }

    /// Writes a call whose first argument is the array `items`, borrowed, and whose second is `last`.
    pub(crate) fn call_with_array(
        &mut self,
        opening: &str,
        items: &[String],
        last: &str,
        closing: &str,
    ) {
        let array = format!("&[{}]", items.join(", "));
        let line = format!("{opening}{array}, {last}{closing}");

        if array.chars().count() + ", ".len() + last.len() <= CALL_WIDTH && self.fits(&line) {
            self.line(&line);

            return;
        }

        self.line(opening);
        self.indented(|inner| {
            inner.array(items);
            inner.line(&format!("{last},"));
        });
        self.line(closing);
    }

    /// Writes the borrowed array `items`, then a comma.
    fn array(&mut self, items: &[String]) {
        let on_one_line = items.join(", ");

        if on_one_line.chars().count() <= ARRAY_WIDTH {
            self.line(&format!("&[{on_one_line}],"));

            return;
        }

        self.line("&[");
        self.indented(|inner| inner.array_items(items));
        self.line("],");
    }

    /// Writes the items of an array that takes several lines: several to a line when each is short.
    fn array_items(&mut self, items: &[String]) {
        let is_short = items
            .iter()
            .all(|item| item.chars().count() <= SHORT_ITEM_WIDTH);

        if is_short {
            self.filled_lines(items);

            return;
        }

        for item in items {
            self.line(&format!("{item},"));
        }
    }

    /// Writes `items` with a comma after each, as many to a line as fit.
    fn filled_lines(&mut self, items: &[String]) {
        let mut line = String::new();

        for item in items {
            let longer = if line.is_empty() {
                format!("{item},")
            } else {
                format!("{line} {item},")
            };

            // `rustfmt` keeps one column free on each line of a filled array.
            if self.depth * INDENT.len() + longer.chars().count() < LINE_WIDTH {
                line = longer;
            } else {
                self.line(&line);
                line = format!("{item},");
            }
        }

        self.line(&line);
    }

    /// Writes a struct value of `fields`, between `opening` and `closing`.
    pub(crate) fn struct_value(&mut self, opening: &str, fields: &[(&str, String)], closing: &str) {
        if fields.is_empty() {
            self.line(&format!("{opening} {{}}{closing}"));
        } else if let Some(on_one_line) = one_line_fields(fields) {
            self.line(&format!("{opening} {{ {on_one_line} }}{closing}"));
        } else {
            self.block_with_end(
                opening,
                |body| {
                    for (name, value) in fields {
                        body.struct_field(name, value);
                    }
                },
                &format!("}}{closing}"),
            );
        }
    }

    /// Writes the public field `name` of a struct.
    pub fn field(&mut self, name: &str, type_text: &str) {
        self.struct_field(&format!("pub {name}"), type_text);
    }

    /// Writes `let name = value;`, the value on its own line when both do not fit on one.
    pub fn binding(&mut self, name: &str, value: &str) {
        self.head_and_content(&format!("let {name} ="), value, ";");
    }

    /// Writes `name: content,`, the content on its own line when both do not fit on one.
    pub fn struct_field(&mut self, name: &str, content: &str) {
        self.head_and_content(&format!("{name}:"), content, ",");
    }

    fn head_and_content(&mut self, head: &str, content: &str, end: &str) {
        let line = format!("{head} {content}{end}");

        if self.fits(&line) {
            self.line(&line);

            return;
        }

        self.line(head);
        self.indented(|inner| inner.line(&format!("{content}{end}")));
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

    /// Whether `line` fits at the current depth.
    #[must_use]
    pub fn fits(&self, line: &str) -> bool {
        self.depth * INDENT.len() + line.chars().count() <= LINE_WIDTH
    }
}

/// The widest `arguments` of a call on one line: a lone one stays beside its call as far as the line goes.
const fn call_width(arguments: &[String]) -> usize {
    if arguments.len() == 1 {
        LINE_WIDTH
    } else {
        CALL_WIDTH
    }
}

/// The fields of a struct value as the one line `rustfmt` leaves them on; none when they are too wide for one.
#[must_use]
pub(crate) fn one_line_fields(fields: &[(&str, String)]) -> Option<String> {
    let written: Vec<String> = fields
        .iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    let on_one_line = written.join(", ");

    (on_one_line.chars().count() <= STRUCT_VALUE_WIDTH).then_some(on_one_line)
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
