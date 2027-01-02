//! The `go.mod` that covers a directory, with the `go.work` that uses it, read as text: no `go`
//! command is run.

use std::fmt;
use std::fs;
use std::io::ErrorKind;

use camino::{Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;
use seampact_paths::node_path;
use thiserror::Error;

const MODULE_FILE: &str = "go.mod";

const WORKSPACE_FILE: &str = "go.work";

const MODULE_VERB: &str = "module";

const REQUIRE_VERB: &str = "require";

const REPLACE_VERB: &str = "replace";

const REPLACE_ARROW: &str = "=>";

const IGNORE_VERB: &str = "ignore";

/// The file of a runtime module that declares its version, and the start of the line that does.
const VERSION_FILE: &str = "version.go";

const VERSION_DECLARATION: &str = "const Version = \"";

const USE_VERB: &str = "use";

const BLOCK_START: &str = "(";

const BLOCK_END: &str = ")";

/// The characters go reads as a word of their own, with or without a space around them.
const PUNCTUATION: [char; 7] = ['(', ')', '[', ']', '{', '}', ','];

/// What opens the comment form go refuses in its files.
const BLOCK_COMMENT_START: &str = "/*";

/// The Go module that covers a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoModule {
    directory: Utf8PathBuf,
    path: String,
    /// The version each required module is written at.
    requires: IndexMap<String, String>,
    replaces: Vec<Replace>,
    /// The paths of the `ignore` lines, as written.
    ignores: Vec<String>,
    workspace: Option<Workspace>,
}

/// The `go.work` that uses the module: the directories it uses and what it replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Workspace {
    used: Vec<Utf8PathBuf>,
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

            let mut module = Self::of(ancestor, &file, &directives)?;

            module.workspace = Workspace::using(ancestor)?;

            return Ok(Some(module));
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

    /// The path of the `ignore` line that covers `path_below_module`, written with `/` from the
    /// directory of the `go.mod`, which `./...` then skips. As the `go` command reads it, a path
    /// after `./` starts at that directory and any other one matches at every depth.
    #[must_use]
    pub fn ignore_line_of(&self, path_below_module: &str) -> Option<&str> {
        if path_below_module.is_empty() {
            return None;
        }

        let directory = between_slashes(path_below_module);

        self.ignores
            .iter()
            .find(|line| match line.strip_prefix("./") {
                Some(from_module) => directory.starts_with(&between_slashes(from_module)),
                None => directory.contains(&between_slashes(line)),
            })
            .map(String::as_str)
    }

    /// The version, without its `v`, that the module builds `module` at: the one of the directory
    /// its `go.work` uses, else the required one, its `replace` followed. `None` when the module
    /// neither uses nor requires it.
    ///
    /// # Errors
    ///
    /// [`GoModuleError`] when a directory that provides `module` declares no version, or a used one
    /// has no `go.mod` to name it.
    pub fn version_of(&self, module: &str) -> Result<Option<String>, GoModuleError> {
        if let Some(workspace) = &self.workspace
            && let Some(directory) = workspace.directory_of(module)?
        {
            return declared_version(directory).map(Some);
        }

        let Some(required) = self.requires.get(module) else {
            return Ok(None);
        };
        let of_workspace = self
            .workspace
            .as_ref()
            .and_then(|workspace| replacement_of(&workspace.replaces, module, required));

        match of_workspace.or_else(|| replacement_of(&self.replaces, module, required)) {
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
        let path = module_path_of(file, directives)?;
        let mut requires = IndexMap::new();
        let mut replaces = Vec::new();
        let mut ignores = Vec::new();

        for directive in directives {
            let refused = |form: &str| unreadable(file, format!("{directive} of it is not {form}"));

            if directive.verb == REQUIRE_VERB {
                let [module, version] = directive.arguments.as_slice() else {
                    return Err(refused("a `require` of a path and a version"));
                };

                requires.insert(module.clone(), version.clone());
            }

            if directive.verb == REPLACE_VERB {
                replaces.push(read_replace(file, directory, directive)?);
            }

            if directive.verb == IGNORE_VERB {
                let [skipped_path] = directive.arguments.as_slice() else {
                    return Err(refused("an `ignore` of one path"));
                };

                ignores.push(skipped_path.clone());
            }
        }

        Ok(Self {
            directory: directory.to_owned(),
            path,
            requires,
            replaces,
            ignores,
            workspace: None,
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

impl Workspace {
    /// The nearest `go.work` at or above `module_directory`, when it uses that directory: the `go`
    /// command refuses to build a module its workspace leaves out, so such a file says nothing.
    fn using(module_directory: &Utf8Path) -> Result<Option<Self>, GoModuleError> {
        for ancestor in module_directory.ancestors() {
            let file = ancestor.join(WORKSPACE_FILE);
            let Some(directives) = read_directives(&file)? else {
                continue;
            };
            let workspace = Self::of(ancestor, &file, &directives)?;
            let uses_module = workspace.used.iter().any(|used| used == module_directory);

            return Ok(uses_module.then_some(workspace));
        }

        Ok(None)
    }

    fn of(
        directory: &Utf8Path,
        file: &Utf8Path,
        directives: &[Directive],
    ) -> Result<Self, GoModuleError> {
        let mut used = Vec::new();
        let mut replaces = Vec::new();

        for directive in directives {
            if directive.verb == USE_VERB {
                let [path] = directive.arguments.as_slice() else {
                    return Err(unreadable(
                        file,
                        format!("{directive} of it is not a `use` of one directory"),
                    ));
                };

                used.push(node_path::resolve(directory, path));
            }

            if directive.verb == REPLACE_VERB {
                replaces.push(read_replace(file, directory, directive)?);
            }
        }

        Ok(Self { used, replaces })
    }

    /// The used directory whose `go.mod` names `module`.
    fn directory_of(&self, module: &str) -> Result<Option<&Utf8Path>, GoModuleError> {
        for directory in &self.used {
            let file = directory.join(MODULE_FILE);
            let Some(directives) = read_directives(&file)? else {
                return Err(unreadable(
                    &file,
                    "a `go.work` uses its directory, and it does not exist",
                ));
            };

            if module_path_of(&file, &directives)? == module {
                return Ok(Some(directory));
            }
        }

        Ok(None)
    }
}

fn module_path_of(file: &Utf8Path, directives: &[Directive]) -> Result<String, GoModuleError> {
    let mut named = directives
        .iter()
        .filter(|directive| directive.verb == MODULE_VERB)
        .map(|directive| directive.arguments.as_slice());

    match (named.next(), named.next()) {
        (Some([path]), None) => Ok(path.clone()),
        (Some(_), Some(_)) => Err(unreadable(file, "it holds two `module` lines")),
        _ => Err(unreadable(
            file,
            "it holds no `module` line naming one path",
        )),
    }
}

/// The `replace` of `directive`, in the file `file` of `directory`.
fn read_replace(
    file: &Utf8Path,
    directory: &Utf8Path,
    directive: &Directive,
) -> Result<Replace, GoModuleError> {
    replace_of(directory, &directive.arguments).ok_or_else(|| {
        unreadable(
            file,
            format!("{directive} of it is not `replace path [version] => replacement [version]`"),
        )
    })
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
            // An empty block.
            (None, [_, opening, closing]) if opening == BLOCK_START && closing == BLOCK_END => {}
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
            Some(mark) if PUNCTUATION.contains(&mark) => {
                let (word, after) = rest.split_at(mark.len_utf8());

                (word.to_owned(), after)
            }
            Some(_) | None => plain_word(rest)?,
        };

        tokens.push(token);
        rest = after.trim_start();
    }

    Ok(tokens)
}

/// The word that starts `rest` and what follows it, which a space, a punctuation or a comment
/// ends.
fn plain_word(rest: &str) -> Result<(String, &str), String> {
    let end = rest
        .find(|character: char| character.is_whitespace() || PUNCTUATION.contains(&character))
        .unwrap_or(rest.len());
    let (word, after) = rest.split_at(end);
    let (word, after) = match word.split_once("//") {
        Some((before_comment, _)) => (before_comment, ""),
        None => (word, after),
    };

    if word.contains(BLOCK_COMMENT_START) {
        return Err("it holds a `/*` comment, which go refuses: write it with `//`".to_owned());
    }

    Ok((word.to_owned(), after))
}

/// `path` with one `/` at each end, so that a search matches whole elements.
fn between_slashes(path: &str) -> String {
    format!("/{}/", path.trim_matches('/'))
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
