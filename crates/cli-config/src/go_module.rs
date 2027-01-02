//! The `go.mod` that covers a directory, read as text: no `go` command is run.

use std::fmt;
use std::fs;
use std::io::ErrorKind;

use camino::{Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;
use seampact_paths::node_path;
use thiserror::Error;

const MODULE_FILE: &str = "go.mod";

const MODULE_VERB: &str = "module";

const REQUIRE_VERB: &str = "require";

const REPLACE_VERB: &str = "replace";

const REPLACE_ARROW: &str = "=>";

/// The file of a runtime module that declares its version, and the start of the line that does.
const VERSION_FILE: &str = "version.go";

const VERSION_DECLARATION: &str = "const Version = \"";

const BLOCK_START: &str = "(";

const BLOCK_END: &str = ")";

/// The Go module that covers a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoModule {
    directory: Utf8PathBuf,
    path: String,
    /// The version each required module is written at.
    requires: IndexMap<String, String>,
    replaces: Vec<Replace>,
}

/// A `replace`, of every version of `module` or of one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Replace {
    module: String,
    only_version: Option<String>,
    by: Replacement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Replacement {
    /// The sources of a directory, whose `version.go` says their version.
    Directory(Utf8PathBuf),
    /// Another module, at this version.
    Version(String),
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

    /// The version, without its `v`, that the module builds `module` at, its `replace` followed;
    /// `None` when it does not require it.
    ///
    /// # Errors
    ///
    /// [`GoModuleError`] when a directory that replaces `module` declares no version.
    pub fn version_of(&self, module: &str) -> Result<Option<String>, GoModuleError> {
        let Some(required) = self.requires.get(module) else {
            return Ok(None);
        };

        match replacement_of(&self.replaces, module, required) {
            None => Ok(Some(release_of(required))),
            Some(Replacement::Version(version)) => Ok(Some(release_of(version))),
            Some(Replacement::Directory(directory)) => declared_version(directory).map(Some),
        }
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
        let mut replaces = Vec::new();

        for directive in directives {
            let refused = |form: &str| unreadable(file, format!("{directive} of it is not {form}"));

            if directive.verb == REQUIRE_VERB {
                let [module, version] = directive.arguments.as_slice() else {
                    return Err(refused("a `require` of a path and a version"));
                };

                requires.insert(module.clone(), version.clone());
            }

            if directive.verb == REPLACE_VERB {
                let replace = replace_of(directory, &directive.arguments)
                    .ok_or_else(|| refused("`replace path [version] => replacement [version]`"))?;

                replaces.push(replace);
            }
        }

        Ok(Self {
            directory: directory.to_owned(),
            path: path.clone(),
            requires,
            replaces,
        })
    }
}

impl fmt::Display for Directive {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "`{} {}`", self.verb, self.arguments.join(" "))
    }
}

/// The `replace` written with `arguments` in a file of `directory`.
fn replace_of(directory: &Utf8Path, arguments: &[String]) -> Option<Replace> {
    let arrow = arguments.iter().position(|word| word == REPLACE_ARROW)?;
    let (left, right) = arguments.split_at_checked(arrow)?;
    let (module, only_version) = match left {
        [module] => (module, None),
        [module, version] => (module, Some(version.clone())),
        _ => return None,
    };
    let by = match right {
        [_, path] if is_file_path(path) => {
            Replacement::Directory(node_path::resolve(directory, path))
        }
        [_, _, version] => Replacement::Version(version.clone()),
        _ => return None,
    };

    Some(Replace {
        module: module.clone(),
        only_version,
        by,
    })
}

/// Whether the right side of a `replace` is a directory, as the `go` command tells it.
fn is_file_path(path: &str) -> bool {
    path == "."
        || path == ".."
        || path.starts_with("./")
        || path.starts_with("../")
        || Utf8Path::new(path).is_absolute()
}

/// The replacement of `module` required at `required`: the one of that version, else of every.
fn replacement_of<'replaces>(
    replaces: &'replaces [Replace],
    module: &str,
    required: &str,
) -> Option<&'replaces Replacement> {
    let of_module = || replaces.iter().filter(|replace| replace.module == module);

    of_module()
        .find(|replace| replace.only_version.as_deref() == Some(required))
        .or_else(|| of_module().find(|replace| replace.only_version.is_none()))
        .map(|replace| &replace.by)
}

fn declared_version(directory: &Utf8Path) -> Result<String, GoModuleError> {
    let file = directory.join(VERSION_FILE);
    let text = fs::read_to_string(&file).map_err(|error| unreadable(&file, error.to_string()))?;

    text.lines()
        .find_map(|line| line.strip_prefix(VERSION_DECLARATION))
        .and_then(|declared| declared.split_once('"'))
        .map(|(version, _)| version.to_owned())
        .ok_or_else(|| unreadable(&file, "it declares no `const Version` text"))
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
