//! The line buffer of the printer: indented lines, blank lines, LF endings.

use crate::language_rules::LanguageRules;

/// Printed lines under one language's rules.
#[derive(Debug)]
pub(crate) struct Lines<'rules> {
    rules: &'rules LanguageRules,
    lines: Vec<String>,
}

impl<'rules> Lines<'rules> {
    pub(crate) fn new(rules: &'rules LanguageRules) -> Self {
        Self {
            rules,
            lines: Vec::new(),
        }
    }

    pub(crate) fn rules(&self) -> &'rules LanguageRules {
        self.rules
    }

    /// Pushes `text` at `depth` indent levels; an empty text is a blank line.
    pub(crate) fn push(&mut self, depth: usize, text: &str) {
        if text.is_empty() {
            self.blank();

            return;
        }

        let indent = " ".repeat(depth * self.rules.indent_width);

        self.lines.push(format!("{indent}{text}"));
    }

    pub(crate) fn blank(&mut self) {
        self.lines.push(String::new());
    }

    /// Pushes `count` blank lines.
    pub(crate) fn blanks(&mut self, count: usize) {
        for _ in 0..count {
            self.blank();
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The lines, each ending with a newline.
    pub(crate) fn into_text(self) -> String {
        let mut text = self.lines.join("\n");

        if !text.is_empty() {
            text.push('\n');
        }

        text
    }
}
