//! The token streams the native generators' files compare as: PHP, Java and Kotlin whitespace
//! aside, Python with its `NEWLINE`, `INDENT` and `DEDENT` tokens.

use crate::generated_compare::{is_word_character, quoted_length, token_length};

/// The language of a generated file the oracle compares as tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeLanguage {
    Php,
    Java,
    Kotlin,
    Python,
}

const PHP_EXTENSION: &str = ".php";
const JAVA_EXTENSION: &str = ".java";
const KOTLIN_EXTENSION: &str = ".kt";
const PYTHON_EXTENSION: &str = ".py";

/// Written where a Python logical line ends.
const NEWLINE_TOKEN: &str = "<NEWLINE>";
/// Written where a logical line is indented one level deeper than the one before.
const INDENT_TOKEN: &str = "<INDENT>";
/// Written once per level a logical line is indented less than the one before.
const DEDENT_TOKEN: &str = "<DEDENT>";

/// The width a tab counts in the indentation of a Python line.
const TAB_WIDTH: usize = 8;

const TRIPLE_DOUBLE_QUOTE: &str = "\"\"\"";
const TRIPLE_SINGLE_QUOTE: &str = "'''";

/// The prefixes a Python string literal takes, in lowercase.
const PYTHON_STRING_PREFIXES: [&str; 8] = ["r", "b", "u", "f", "rb", "br", "fr", "rf"];

impl NativeLanguage {
    /// The language of the file at `path`, `None` for any other file.
    pub(crate) fn of_path(path: &str) -> Option<Self> {
        [
            (PHP_EXTENSION, Self::Php),
            (JAVA_EXTENSION, Self::Java),
            (KOTLIN_EXTENSION, Self::Kotlin),
            (PYTHON_EXTENSION, Self::Python),
        ]
        .into_iter()
        .find(|(extension, _)| path.ends_with(extension))
        .map(|(_, language)| language)
    }
}

/// The tokens of `text` in `language`: a comment or a string is one token, a word one token, any
/// other character one token; Python adds `<NEWLINE>`, `<INDENT>` and `<DEDENT>`.
pub(crate) fn native_tokens(language: NativeLanguage, text: &str) -> Vec<&str> {
    match language {
        NativeLanguage::Python => python_tokens(text),
        NativeLanguage::Php | NativeLanguage::Java | NativeLanguage::Kotlin => {
            c_like_tokens(language, text)
        }
    }
}

fn c_like_tokens(language: NativeLanguage, text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut rest = text.trim_start();

    while let Some(first) = rest.chars().next() {
        let length = c_like_token_length(language, rest, first);
        let (token, after) = rest.split_at(length);

        tokens.push(token);
        rest = after.trim_start();
    }

    tokens
}

/// The length of the token `rest` starts with: the triple-quoted strings of Java and Kotlin and
/// the `#` comments of PHP (but not its `#[` attributes), else the length of a JavaScript token,
/// whose comments, quotes and words these languages share.
fn c_like_token_length(language: NativeLanguage, rest: &str, first: char) -> usize {
    let has_triple_strings = matches!(language, NativeLanguage::Java | NativeLanguage::Kotlin);

    if has_triple_strings && rest.starts_with(TRIPLE_DOUBLE_QUOTE) {
        return triple_quoted_length(rest, TRIPLE_DOUBLE_QUOTE);
    }

    if language == NativeLanguage::Php && first == '#' && !rest.starts_with("#[") {
        return line_length(rest);
    }

    token_length(rest, first)
}

/// The length of a string quoted by `triple`, its closing `triple` included; an unterminated one
/// ends with the text.
fn triple_quoted_length(rest: &str, triple: &str) -> usize {
    let mut search_from = triple.len();

    while let Some(offset) = rest.get(search_from..).and_then(|tail| tail.find(triple)) {
        let end = search_from + offset;
        let is_escaped = rest.get(..end).is_some_and(|before| before.ends_with('\\'));

        if !is_escaped {
            return end + triple.len();
        }

        search_from = end + 1;
    }

    rest.len()
}

fn line_length(rest: &str) -> usize {
    rest.find('\n').unwrap_or(rest.len())
}

/// The state of the Python scan: the indentation levels open, and whether a logical line is open.
struct PythonScan<'text> {
    tokens: Vec<&'text str>,
    indents: Vec<usize>,
    bracket_depth: usize,
    at_line_start: bool,
}

fn python_tokens(text: &str) -> Vec<&str> {
    let mut scan = PythonScan {
        tokens: Vec::new(),
        indents: vec![0],
        bracket_depth: 0,
        at_line_start: true,
    };
    let mut rest = text;

    while !rest.is_empty() {
        rest = if scan.at_line_start && scan.bracket_depth == 0 {
            scan.line_start(rest)
        } else {
            scan.inside_line(rest)
        };
    }

    scan.finish()
}

impl<'text> PythonScan<'text> {
    /// Reads the indentation of the physical line `rest` starts with: a blank line or a line of
    /// one comment leaves the levels alone, any other line opens a logical line.
    fn line_start(&mut self, rest: &'text str) -> &'text str {
        let (width, after_indent) = indentation_of(rest);

        if after_indent.is_empty() {
            return after_indent;
        }

        if let Some(after_newline) = after_indent
            .strip_prefix("\r\n")
            .or_else(|| after_indent.strip_prefix('\n'))
        {
            return after_newline;
        }

        if after_indent.starts_with('#') {
            let (comment, after_comment) = after_indent.split_at(line_length(after_indent));

            self.tokens.push(comment.trim_end());

            return after_comment;
        }

        self.set_level(width);
        self.at_line_start = false;

        after_indent
    }

    fn set_level(&mut self, width: usize) {
        while self.indents.last().is_some_and(|level| width < *level) && self.indents.len() > 1 {
            self.indents.pop();
            self.tokens.push(DEDENT_TOKEN);
        }

        if self.indents.last().is_some_and(|level| width > *level) {
            self.indents.push(width);
            self.tokens.push(INDENT_TOKEN);
        }
    }

    /// Reads one token or one skipped character of a logical line, and returns what follows.
    fn inside_line(&mut self, rest: &'text str) -> &'text str {
        let Some(first) = rest.chars().next() else {
            return rest;
        };

        if let Some(after_continuation) = rest
            .strip_prefix("\\\r\n")
            .or_else(|| rest.strip_prefix("\\\n"))
        {
            return after_continuation;
        }

        if matches!(first, ' ' | '\t' | '\r') {
            return rest.get(first.len_utf8()..).unwrap_or_default();
        }

        if first == '\n' {
            if self.bracket_depth == 0 {
                self.tokens.push(NEWLINE_TOKEN);
                self.at_line_start = true;
            }

            return rest.get(first.len_utf8()..).unwrap_or_default();
        }

        let length = self.token_length(rest, first);
        let (token, after) = rest.split_at(length);

        self.tokens.push(token.trim_end());

        after
    }

    fn token_length(&mut self, rest: &str, first: char) -> usize {
        match first {
            '#' => line_length(rest),
            '(' | '[' | '{' => {
                self.bracket_depth += 1;

                first.len_utf8()
            }
            ')' | ']' | '}' => {
                self.bracket_depth = self.bracket_depth.saturating_sub(1);

                first.len_utf8()
            }
            '"' | '\'' => python_string_length(rest, first),
            character if is_word_character(character) => word_or_prefixed_string_length(rest),
            character => character.len_utf8(),
        }
    }

    /// Closes the open logical line and every level still open.
    fn finish(mut self) -> Vec<&'text str> {
        if !self.at_line_start {
            self.tokens.push(NEWLINE_TOKEN);
        }

        while self.indents.len() > 1 {
            self.indents.pop();
            self.tokens.push(DEDENT_TOKEN);
        }

        self.tokens
    }
}

/// The width of the indentation `rest` starts with, and what follows it.
fn indentation_of(rest: &str) -> (usize, &str) {
    let mut width = 0;

    for (index, character) in rest.char_indices() {
        match character {
            ' ' => width += 1,
            '\t' => width = (width / TAB_WIDTH + 1) * TAB_WIDTH,
            _ => return (width, rest.get(index..).unwrap_or_default()),
        }
    }

    (width, "")
}

/// The length of a string literal starting at `rest`: a triple-quoted one spans lines.
fn python_string_length(rest: &str, quote: char) -> usize {
    let triple = if quote == '"' {
        TRIPLE_DOUBLE_QUOTE
    } else {
        TRIPLE_SINGLE_QUOTE
    };

    if rest.starts_with(triple) {
        return triple_quoted_length(rest, triple);
    }

    quoted_length(rest, quote)
}

/// The length of a word, or of a string literal when the word is its prefix (`rb"..."`).
fn word_or_prefixed_string_length(rest: &str) -> usize {
    let word_length = rest
        .find(|character: char| !is_word_character(character))
        .unwrap_or(rest.len());
    let word = rest.get(..word_length).unwrap_or_default();
    let is_prefix = PYTHON_STRING_PREFIXES.contains(&word.to_ascii_lowercase().as_str());

    match rest
        .get(word_length..)
        .and_then(|after| after.chars().next())
    {
        Some(quote @ ('"' | '\'')) if is_prefix => {
            let after_prefix = rest.get(word_length..).unwrap_or_default();

            word_length + python_string_length(after_prefix, quote)
        }
        _ => word_length,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(language: NativeLanguage, text: &str) -> Vec<&str> {
        native_tokens(language, text)
    }

    #[test]
    fn the_language_follows_the_extension() {
        assert_eq!(
            NativeLanguage::of_path("app/Generated/Api/Task.php"),
            Some(NativeLanguage::Php)
        );
        assert_eq!(
            NativeLanguage::of_path("com/example/Task.java"),
            Some(NativeLanguage::Java)
        );
        assert_eq!(
            NativeLanguage::of_path("src/Task.kt"),
            Some(NativeLanguage::Kotlin)
        );
        assert_eq!(
            NativeLanguage::of_path("generated/api/routes.py"),
            Some(NativeLanguage::Python)
        );
        assert_eq!(NativeLanguage::of_path("generated/api/routes.pyi"), None);
        assert_eq!(NativeLanguage::of_path("a.json"), None);
    }

    #[test]
    fn a_php_change_of_whitespace_only_gives_the_same_tokens() {
        let compact = "<?php\nfinal class Task { public function id(): string { return 'a'; } }\n";
        let spread = "<?php\n\nfinal class Task\n{\n    public function id(): string\n    {\n        return 'a';\n    }\n}\n";

        assert_eq!(
            tokens(NativeLanguage::Php, compact),
            tokens(NativeLanguage::Php, spread)
        );
    }

    #[test]
    fn a_php_change_of_a_token_gives_other_tokens() {
        let before = "<?php\nreturn 'a';\n";
        let after = "<?php\nreturn 'b';\n";

        assert_ne!(
            tokens(NativeLanguage::Php, before),
            tokens(NativeLanguage::Php, after)
        );
    }

    #[test]
    fn a_php_string_holding_comment_marks_is_one_token_and_an_attribute_is_not_a_comment() {
        let text = "<?php\n#[Route('/a//b')]\n# a comment\n$x = 1;\n";

        assert_eq!(
            tokens(NativeLanguage::Php, text),
            [
                "<",
                "?",
                "php",
                "#",
                "[",
                "Route",
                "(",
                "'/a//b'",
                ")",
                "]",
                "# a comment",
                "$x",
                "=",
                "1",
                ";"
            ]
        );
    }

    #[test]
    fn a_java_text_block_is_one_token_whose_whitespace_counts() {
        let text = "String a = \"\"\"\n  x \"quoted\"\n  \"\"\";";

        assert_eq!(
            tokens(NativeLanguage::Java, text),
            ["String", "a", "=", "\"\"\"\n  x \"quoted\"\n  \"\"\"", ";"]
        );
        assert_ne!(
            tokens(NativeLanguage::Java, text),
            tokens(NativeLanguage::Java, &text.replace("  x", "    x"))
        );
    }

    #[test]
    fn a_kotlin_change_of_whitespace_only_gives_the_same_tokens() {
        let compact = "data class Task(val id: String, val title: String?)";
        let spread = "data class Task(\n    val id: String,\n    val title: String?,\n)";

        assert_ne!(
            tokens(NativeLanguage::Kotlin, compact),
            tokens(NativeLanguage::Kotlin, spread),
            "a trailing comma is a token"
        );
        assert_eq!(
            tokens(NativeLanguage::Kotlin, compact),
            tokens(
                NativeLanguage::Kotlin,
                "data  class Task( val id: String,\n val title:\nString? )"
            )
        );
    }

    #[test]
    fn python_wrapping_inside_brackets_is_free() {
        let one_line = "value = call(first, second, third)\n";
        let wrapped = "value = call(\n    first,\n        second,\n  third\n)\n";

        assert_eq!(
            tokens(NativeLanguage::Python, one_line),
            tokens(NativeLanguage::Python, wrapped)
        );
    }

    #[test]
    fn python_indentation_is_kept() {
        let nested = "if ready:\n    run()\n";
        let flat = "if ready:\nrun()\n";

        assert_eq!(
            tokens(NativeLanguage::Python, nested),
            [
                "if",
                "ready",
                ":",
                "<NEWLINE>",
                "<INDENT>",
                "run",
                "(",
                ")",
                "<NEWLINE>",
                "<DEDENT>"
            ]
        );
        assert_ne!(
            tokens(NativeLanguage::Python, nested),
            tokens(NativeLanguage::Python, flat)
        );
    }

    #[test]
    fn python_indentation_width_does_not_matter_but_the_levels_do() {
        let four = "class A:\n    def f(self):\n        pass\n";
        let two = "class A:\n  def f(self):\n    pass\n";
        let one_level = "class A:\n    def f(self):\n    pass\n";

        assert_eq!(
            tokens(NativeLanguage::Python, four),
            tokens(NativeLanguage::Python, two)
        );
        assert_ne!(
            tokens(NativeLanguage::Python, four),
            tokens(NativeLanguage::Python, one_level)
        );
    }

    #[test]
    fn python_blank_and_comment_lines_leave_the_levels_alone() {
        let plain = "def f():\n    a = 1\n    return a\n";
        let spaced = "def f():\n\n    a = 1\n\n# note\n    return a\n";

        let without_comment: Vec<&str> = tokens(NativeLanguage::Python, spaced)
            .into_iter()
            .filter(|token| *token != "# note")
            .collect();

        assert_eq!(tokens(NativeLanguage::Python, plain), without_comment);
    }

    #[test]
    fn a_python_docstring_is_one_token_and_a_prefix_belongs_to_its_string() {
        let text = "def f():\n    \"\"\"One.\n\n    Two.\n    \"\"\"\n    return rb'x'\n";
        let found = tokens(NativeLanguage::Python, text);

        assert!(found.contains(&"\"\"\"One.\n\n    Two.\n    \"\"\""));
        assert!(found.contains(&"rb'x'"));
    }
}
