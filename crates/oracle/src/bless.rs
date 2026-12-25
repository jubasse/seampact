//! The expected files `--bless` writes: what a run produced, collected case by case and written
//! only once every case has produced its outputs.

use camino::{Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;

use crate::OracleError;

/// What a run does with the outputs of its subject.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ExpectedFilesUse {
    /// They are compared with the expected files.
    #[default]
    Compare,
    /// They become the expected files.
    Bless,
}

/// One expected file as blessed: its path and its bytes, none when the run no longer produces it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlessedFile {
    /// The expected file.
    pub path: Utf8PathBuf,
    /// What the file holds from now on; the file is deleted when absent.
    pub content: Option<Vec<u8>>,
}

impl BlessedFile {
    pub(crate) fn written(path: Utf8PathBuf, content: impl Into<Vec<u8>>) -> Self {
        Self {
            path,
            content: Some(content.into()),
        }
    }

    pub(crate) const fn removed(path: Utf8PathBuf) -> Self {
        Self {
            path,
            content: None,
        }
    }
}

/// How many expected files a bless added, changed, removed and left as they were.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BlessSummary {
    /// Files that did not exist.
    pub added: usize,
    /// Files with new bytes.
    pub changed: usize,
    /// Files the run no longer produces.
    pub removed: usize,
    /// Files that already held what the run produced.
    pub unchanged: usize,
}

/// Writes every blessed file, deleting those without content.
///
/// # Errors
///
/// [`OracleError::Shape`] when two cases bless one path differently, before anything is written;
/// [`OracleError::Read`] or [`OracleError::Write`] when a file cannot be reached.
pub fn write_blessed_files(files: Vec<BlessedFile>) -> Result<BlessSummary, OracleError> {
    let contents = one_content_per_path(files)?;
    let mut summary = BlessSummary::default();

    for (path, content) in contents {
        let held = held_bytes(&path)?;

        match (held, content) {
            (None, None) => {}
            (Some(held), Some(content)) if held == content => summary.unchanged += 1,
            (held, Some(content)) => {
                write_file(&path, &content)?;

                if held.is_some() {
                    summary.changed += 1;
                } else {
                    summary.added += 1;
                }
            }
            (Some(_), None) => {
                std::fs::remove_file(&path).map_err(|source| OracleError::Write {
                    path: path.clone(),
                    source,
                })?;
                summary.removed += 1;
            }
        }
    }

    Ok(summary)
}

fn one_content_per_path(
    files: Vec<BlessedFile>,
) -> Result<IndexMap<Utf8PathBuf, Option<Vec<u8>>>, OracleError> {
    let mut contents: IndexMap<Utf8PathBuf, Option<Vec<u8>>> = IndexMap::new();

    for file in files {
        if let Some(earlier) = contents.get(&file.path)
            && *earlier != file.content
        {
            return Err(OracleError::Shape {
                path: file.path,
                problem: "two cases bless this file differently".to_owned(),
            });
        }

        contents.insert(file.path, file.content);
    }

    Ok(contents)
}

/// The bytes of the file at `path`, none when there is no such file.
fn held_bytes(path: &Utf8Path) -> Result<Option<Vec<u8>>, OracleError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(OracleError::Read {
            path: path.to_owned(),
            source,
        }),
    }
}

fn write_file(path: &Utf8Path, content: &[u8]) -> Result<(), OracleError> {
    let write_error = |source| OracleError::Write {
        path: path.to_owned(),
        source,
    };

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(write_error)?;
    }

    std::fs::write(path, content).map_err(write_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory() -> (tempfile::TempDir, Utf8PathBuf) {
        let temporary = tempfile::tempdir().unwrap();
        let path = Utf8PathBuf::from_path_buf(temporary.path().to_owned()).unwrap();

        (temporary, path)
    }

    #[test]
    fn every_file_is_added_changed_removed_or_left_as_it_is() {
        let (_temporary, directory) = directory();

        std::fs::write(directory.join("changed"), "old").unwrap();
        std::fs::write(directory.join("kept"), "same").unwrap();
        std::fs::write(directory.join("gone"), "old").unwrap();

        let summary = write_blessed_files(vec![
            BlessedFile::written(directory.join("new/added"), "new"),
            BlessedFile::written(directory.join("changed"), "new"),
            BlessedFile::written(directory.join("kept"), "same"),
            BlessedFile::removed(directory.join("gone")),
            BlessedFile::removed(directory.join("never there")),
        ])
        .unwrap();

        assert_eq!(
            summary,
            BlessSummary {
                added: 1,
                changed: 1,
                removed: 1,
                unchanged: 1,
            }
        );
        assert_eq!(
            std::fs::read_to_string(directory.join("new/added")).unwrap(),
            "new"
        );
        assert!(!directory.join("gone").exists());
    }

    #[test]
    fn two_cases_blessing_one_file_differently_write_nothing() {
        let (_temporary, directory) = directory();

        let refused = write_blessed_files(vec![
            BlessedFile::written(directory.join("first"), "a"),
            BlessedFile::written(directory.join("shared"), "a"),
            BlessedFile::written(directory.join("shared"), "b"),
        ]);

        assert!(refused.is_err());
        assert!(!directory.join("first").exists());
    }
}
