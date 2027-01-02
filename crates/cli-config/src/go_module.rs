//! The `go.mod` that covers a directory, read as text: no `go` command is run.

use std::fmt;
use std::fs;
use std::io::ErrorKind;

use camino::{Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;
use thiserror::Error;

const MODULE_FILE: &str = "go.mod";

const MODULE_VERB: &str = "module";

const REQUIRE_VERB: &str = "require";

const BLOCK_START: &str = "(";

const BLOCK_END: &str = ")";

/// The Go module that covers a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoModule {
    directory: Utf8PathBuf,
    path: String,
    /// The version each required module is written at.
    requires: IndexMap<String, String>,
}

/// A `go.mod`, or a file it leads to, that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{file}: {reason}")]
pub struct GoModuleError {
    /// The file.
    pub file: Utf8PathBuf,
    /// Why it cannot be read.
    pub reason: String,
}

/// One line of a file, with the verb of the block that holds it.
#[derive(Debug)]
struct Directive {
    verb: String,
    arguments: Vec<String>,
}

impl GoModule {
    /// The module of the nearest `go.mod` at or above `directory`, which need not exist; `None`
    /// without one.
    ///
    /// # Errors
    ///
    /// [`GoModuleError`] when that file cannot be read or names no module.
    pub fn covering(directory: &Utf8Path) -> Result<Option<Self>, GoModuleError> {
        for ancestor in directory.ancestors() {
            let file = ancestor.join(MODULE_FILE);
            let Some(directives) = read_directives(&file)? else {
                continue;
            };

            return Self::of(ancestor, &file, &directives).map(Some);
        }

        Ok(None)
    }

    /// The path the `module` line writes, which every import path of the module starts with.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The directory of the `go.mod`.
    #[must_use]
    pub fn directory(&self) -> &Utf8Path {
        &self.directory
    }

    /// The version, without its `v`, that the module builds `module` at; `None` when it does not
    /// require it.
    #[must_use]
    pub fn version_of(&self, module: &str) -> Option<String> {
        self.requires
            .get(module)
            .map(|required| release_of(required))
    }

    fn of(
        directory: &Utf8Path,
        file: &Utf8Path,
        directives: &[Directive],
    ) -> Result<Self, GoModuleError> {
        let named = directives
            .iter()
            .find(|directive| directive.verb == MODULE_VERB);
        let Some([path]) = named.map(|directive| directive.arguments.as_slice()) else {
            return Err(unreadable(
                file,
                "it holds no `module` line naming one path",
            ));
        };

        let mut requires = IndexMap::new();

        for directive in directives {
            if directive.verb != REQUIRE_VERB {
                continue;
            }

            let [module, version] = directive.arguments.as_slice() else {
                return Err(unreadable(
                    file,
                    format!("a `require` of it is not a path and a version: {directive}"),
                ));
            };

            requires.insert(module.clone(), version.clone());
        }

        Ok(Self {
            directory: directory.to_owned(),
            path: path.clone(),
            requires,
        })
    }
}

impl fmt::Display for Directive {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "`{} {}`", self.verb, self.arguments.join(" "))
    }
}

fn release_of(version: &str) -> String {
    version.strip_prefix('v').unwrap_or(version).to_owned()
}

fn unreadable(file: &Utf8Path, reason: impl Into<String>) -> GoModuleError {
    GoModuleError {
        file: file.to_owned(),
        reason: reason.into(),
    }
}

/// The directives of `file`, `None` when it does not exist.
fn read_directives(file: &Utf8Path) -> Result<Option<Vec<Directive>>, GoModuleError> {
    match fs::read_to_string(file) {
        Ok(text) => directives_of(&text)
            .map(Some)
            .map_err(|reason| unreadable(file, reason)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(unreadable(file, error.to_string())),
    }
}

fn directives_of(text: &str) -> Result<Vec<Directive>, String> {
    let mut directives = Vec::new();
    let mut block: Option<String> = None;

    for line in text.lines() {
        let mut tokens = tokens_of(line)?;

        match (&block, tokens.as_slice()) {
            (_, []) => {}
            (Some(_), [only]) if only == BLOCK_END => block = None,
            (Some(verb), _) => directives.push(Directive {
                verb: verb.clone(),
                arguments: tokens,
            }),
            (None, [verb, opening]) if opening == BLOCK_START => block = Some(verb.clone()),
            (None, _) => {
                let verb = tokens.remove(0);

                directives.push(Directive {
                    verb,
                    arguments: tokens,
                });
            }
        }
    }

    if let Some(verb) = block {
        return Err(format!("its `{verb}` block is not closed"));
    }

    Ok(directives)
}

/// The words of one line, without its comment and the quotes of a quoted word.
fn tokens_of(line: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut rest = line.trim_start();

    while !rest.is_empty() && !rest.starts_with("//") {
        let (token, after) = match rest.chars().next() {
            Some(quote @ ('"' | '`')) => quoted_word(rest, quote)?,
            _ => {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                let (word, after) = rest.split_at(end);
                let (word, comment) = match word.find("//") {
                    Some(start) => word.split_at(start),
                    None => (word, ""),
                };

                (word.to_owned(), if comment.is_empty() { after } else { "" })
            }
        };

        tokens.push(token);
        rest = after.trim_start();
    }

    Ok(tokens)
}

/// The text between the `quote` that starts `rest` and the one that closes it, and what follows.
fn quoted_word(rest: &str, quote: char) -> Result<(String, &str), String> {
    let mut word = String::new();
    let mut characters = rest.char_indices().skip(1);

    while let Some((position, character)) = characters.next() {
        if character == quote {
            let after = rest.get(position + quote.len_utf8()..).unwrap_or_default();

            return Ok((word, after));
        }

        if character != '\\' || quote == '`' {
            word.push(character);

            continue;
        }

        match characters.next() {
            Some((_, escaped @ ('\\' | '"'))) => word.push(escaped),
            _ => return Err("it holds an escape other than `\\\\` and `\\\"`".to_owned()),
        }
    }

    Err("it holds a quoted word that is not closed".to_owned())
}
