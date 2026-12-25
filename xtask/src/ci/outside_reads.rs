//! The repository paths outside its own directory that each crate names in a string literal.

use std::collections::BTreeSet;
use std::fs;

use anyhow::Context;
use camino::Utf8Path;

use super::crate_graph::CrateGraph;

/// The only top directory a crate may name alone: its tests walk all of it.
const WALKED_DIRECTORY: &str = "fixtures";

/// The directory whose packages are scanned.
const CRATES_DIRECTORY: &str = "crates/";

/// Which crates read which repository paths, as their sources name them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutsideReads {
    /// (package name, repository-relative file or directory it names).
    reads: BTreeSet<(String, String)>,
}

impl OutsideReads {
    /// Scans the `.rs` files of every crate of `graph`.
    ///
    /// A literal counts when it resolves, from the file, from its crate or from the repository root,
    /// to a path below a top directory and outside the crate. A path that does not exist counts too,
    /// so a deleted file still selects its readers.
    pub fn scan(workspace_root: &Utf8Path, graph: &CrateGraph) -> anyhow::Result<Self> {
        let mut scanned = Self::default();

        for (directory, package) in graph.packages() {
            if !directory.starts_with(CRATES_DIRECTORY) {
                continue;
            }

            for file in rust_files(workspace_root, directory)? {
                let text = fs::read_to_string(workspace_root.join(&file))
                    .with_context(|| format!("cannot read {file}"))?;

                scanned.add_file(workspace_root, package, directory, &file, &text);
            }
        }

        Ok(scanned)
    }

    fn add_file(
        &mut self,
        workspace_root: &Utf8Path,
        package: &str,
        crate_directory: &str,
        file: &str,
        text: &str,
    ) {
        let file_directory = file.rsplit_once('/').map_or("", |(directory, _)| directory);

        for literal in path_literals(text) {
            for base in [file_directory, crate_directory, ""] {
                let Some(path) = resolved(base, &literal) else {
                    continue;
                };

                if is_read_of_another_place(workspace_root, crate_directory, &path) {
                    self.reads.insert((package.to_owned(), path));
                }
            }
        }
    }

    /// The crates that name `path` or a directory above it.
    pub fn readers_of<'reads>(&'reads self, path: &str) -> impl Iterator<Item = &'reads str> {
        self.reads
            .iter()
            .filter(move |(_, read)| {
                path.strip_prefix(read.as_str())
                    .is_some_and(|below| below.is_empty() || below.starts_with('/'))
            })
            .map(|(package, _)| package.as_str())
    }
}

fn is_read_of_another_place(workspace_root: &Utf8Path, crate_directory: &str, path: &str) -> bool {
    let inside_own_crate = path
        .strip_prefix(crate_directory)
        .is_some_and(|below| below.is_empty() || below.starts_with('/'));

    if inside_own_crate {
        return false;
    }

    match path.split_once('/') {
        Some((top, _)) => workspace_root.join(top).is_dir(),
        None => path == WALKED_DIRECTORY,
    }
}

/// The string literals of `text` that may name a path: path characters only, up to the closing quote,
/// a format argument or an anchor.
fn path_literals(text: &str) -> Vec<String> {
    let is_path_character =
        |character: char| character.is_ascii_alphanumeric() || "_./-".contains(character);

    text.match_indices('"')
        .filter_map(|(quote, _)| {
            let after_quote = text.get(quote + 1..)?;
            let end = after_quote.find(|character| !is_path_character(character))?;
            let literal = after_quote.get(..end)?;
            let terminator = after_quote.get(end..)?.chars().next()?;

            let literal = match terminator {
                '"' | '#' | '$' => literal,
                // The last segment is only the start of a formatted name.
                '{' => literal.rsplit_once('/')?.0,
                _ => return None,
            };

            (literal.contains('/') || literal == WALKED_DIRECTORY).then(|| literal.to_owned())
        })
        .collect()
}

/// `literal` read from `base`, `.` and `..` applied; `None` when it climbs above the repository.
fn resolved(base: &str, literal: &str) -> Option<String> {
    let mut segments: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();

    for part in literal.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                segments.pop()?;
            }
            name => segments.push(name),
        }
    }

    (!segments.is_empty()).then(|| segments.join("/"))
}

fn rust_files(workspace_root: &Utf8Path, directory: &str) -> anyhow::Result<Vec<String>> {
    let mut pending = vec![directory.to_owned()];
    let mut files = Vec::new();

    while let Some(directory) = pending.pop() {
        let entries = workspace_root
            .join(&directory)
            .read_dir_utf8()
            .with_context(|| format!("cannot list {directory}"))?;

        for entry in entries {
            let entry = entry.with_context(|| format!("cannot list {directory}"))?;
            let path = format!("{directory}/{}", entry.file_name());

            if entry.path().is_dir() {
                pending.push(path);
            } else if entry.path().extension() == Some("rs") {
                files.push(path);
            }
        }
    }

    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_is_read_up_to_its_quote_anchor_or_format_argument() {
        let text = r#"include_str!("../../docs/ir/a.md"); "docs/b.md#anchor"; "fixtures/golden/pack-{name}";
            join("fixtures"); "two words/no"; "plain""#;

        assert_eq!(
            path_literals(text),
            [
                "../../docs/ir/a.md",
                "docs/b.md",
                "fixtures/golden",
                "fixtures"
            ]
        );
    }

    #[test]
    fn a_literal_resolves_from_its_base_and_never_leaves_the_repository() {
        assert_eq!(
            resolved("crates/ir/tests", "../../../fixtures/expected").as_deref(),
            Some("fixtures/expected")
        );
        assert_eq!(resolved("crates/ir", "../../.."), None);
    }
}
