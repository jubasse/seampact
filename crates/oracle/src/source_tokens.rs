//! The tokens of a generated file as its language reads them: where a version literal is found.

use crate::native_tokens::{NativeLanguage, native_tokens};

/// The extensions of the web languages read as tokens; the native languages are
/// [`NativeLanguage`]'s.
const WEB_EXTENSIONS: [&str; 6] = [".ts", ".tsx", ".js", ".mjs", ".cjs", ".json"];

/// Whether the file at `path` is in a language read as tokens.
#[must_use]
pub(crate) fn has_tokens(path: &str) -> bool {
    NativeLanguage::of_path(path).is_some()
        || WEB_EXTENSIONS
            .iter()
            .any(|extension| path.ends_with(extension))
}

/// The tokens of a generated file as its language reads them, each a slice of `text`.
pub(crate) fn file_tokens<'text>(path: &str, text: &'text str) -> Vec<&'text str> {
    match NativeLanguage::of_path(path) {
        Some(language) => native_tokens(language, text),
        None => source_tokens(text),
    }
}

/// The tokens of a JavaScript, TypeScript or JSON text, whitespace aside: a comment, a string or
/// a template literal is one token, a word one token, any other character one token.
fn source_tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut rest = text.trim_start();

    while let Some(first) = rest.chars().next() {
        let length = token_length(rest, first);
        let (token, after) = rest.split_at(length);

        tokens.push(token);
        rest = after.trim_start();
    }

    tokens
}

/// The length in bytes of the token `rest` starts with, `first` its first character; always on a
/// character boundary and at least that character.
pub(crate) fn token_length(rest: &str, first: char) -> usize {
    if rest.starts_with("//") {
        return rest.find('\n').unwrap_or(rest.len());
    }

    if rest.starts_with("/*") {
        return rest.find("*/").map_or(rest.len(), |end| end + "*/".len());
    }

    let length = match first {
        '"' | '\'' => quoted_length(rest, first),
        '`' => template_length(rest),
        character if is_word_character(character) => rest
            .find(|character: char| !is_word_character(character))
            .unwrap_or(rest.len()),
        character => character.len_utf8(),
    };

    length.max(first.len_utf8())
}

/// A word character: ASCII letters and digits, `_`, `$` and every non-ASCII character.
pub(crate) fn is_word_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '_' | '$') || !character.is_ascii()
}

/// The length of a quoted string, its closing quote included; an unterminated one ends at its line.
pub(crate) fn quoted_length(rest: &str, quote: char) -> usize {
    let mut characters = rest.char_indices().skip(1);

    while let Some((index, character)) = characters.next() {
        match character {
            '\\' => {
                characters.next();
            }
            '\n' => return index,
            _ if character == quote => return index + character.len_utf8(),
            _ => {}
        }
    }

    rest.len()
}

/// The length of a template literal, its `${...}` substitutions included.
fn template_length(rest: &str) -> usize {
    let mut characters = rest.char_indices().skip(1).peekable();
    let mut substitution_depth = 0_usize;

    while let Some((index, character)) = characters.next() {
        match character {
            '\\' => {
                characters.next();
            }
            '`' if substitution_depth == 0 => return index + 1,
            '$' if characters.peek().is_some_and(|(_, next)| *next == '{') => {
                characters.next();
                substitution_depth += 1;
            }
            '}' if substitution_depth > 0 => substitution_depth -= 1,
            _ => {}
        }
    }

    rest.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_templates_and_comments_are_one_token() {
        let text = "const a = `x ${ b } y`; // a  comment\nconst c = 'p  q';";

        assert_eq!(
            file_tokens("a.js", text),
            [
                "const",
                "a",
                "=",
                "`x ${ b } y`",
                ";",
                "// a  comment",
                "const",
                "c",
                "=",
                "'p  q'",
                ";"
            ]
        );
    }
}
