//! The expected files `--bless` writes: what a run produced, collected case by case and written
//! only once every case has produced its outputs.

use std::collections::BTreeMap;

use camino::{Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;

use crate::{OracleError, sha256_hex};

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

impl BlessSummary {
    /// Whether no file was added, changed or removed.
    #[must_use]
    pub const fn changes_nothing(&self) -> bool {
        self.added == 0 && self.changed == 0 && self.removed == 0
    }

    fn count(&mut self, before: Option<&[u8]>, after: Option<&[u8]>) {
        match (before, after) {
            (None, None) => {}
            (Some(before), Some(after)) if before == after => self.unchanged += 1,
            (Some(_), Some(_)) => self.changed += 1,
            (None, Some(_)) => self.added += 1,
            (Some(_), None) => self.removed += 1,
        }
    }
}

/// The expected files a bless wrote, each with the bytes it held before the first write.
#[derive(Debug, Default)]
pub struct BlessSession {
    held_at_start: IndexMap<Utf8PathBuf, Option<Vec<u8>>>,
}

impl BlessSession {
    /// Writes every file of one run, deleting those without content, and counts what it changed.
    ///
    /// # Errors
    ///
    /// [`OracleError::Shape`] when two cases bless one path differently, before anything is
    /// written; [`OracleError::Read`] or [`OracleError::Write`] when a file cannot be reached.
    pub fn write(&mut self, files: Vec<BlessedFile>) -> Result<BlessSummary, OracleError> {
        let contents = one_content_per_path(files)?;
        let mut summary = BlessSummary::default();

        for (path, content) in contents {
            let held = held_bytes(&path)?;

            summary.count(held.as_deref(), content.as_deref());

            let differs = held != content;

            // Held before the write, so a write that fails halfway is put back too.
            self.held_at_start.entry(path.clone()).or_insert(held);

            if differs {
                set_content(&path, content.as_deref())?;
            }
        }

        Ok(summary)
    }

    /// What the files hold now against what they held before the first write.
    ///
    /// # Errors
    ///
    /// [`OracleError::Read`] when a file cannot be read.
    pub fn summary(&self) -> Result<BlessSummary, OracleError> {
        let mut summary = BlessSummary::default();

        for (path, before) in &self.held_at_start {
            summary.count(before.as_deref(), held_bytes(path)?.as_deref());
        }

        Ok(summary)
    }

    /// A digest of what differs from the start: two equal digests are the same expected files.
    ///
    /// # Errors
    ///
    /// [`OracleError::Read`] when a file cannot be read.
    pub fn state(&self) -> Result<String, OracleError> {
        let mut differing = BTreeMap::new();

        for (path, before) in &self.held_at_start {
            let held = held_bytes(path)?;

            if held != *before {
                differing.insert(path, held.as_deref().map(sha256_hex));
            }
        }

        let lines: Vec<String> = differing
            .iter()
            .map(|(path, hash)| format!("{path}\0{}", hash.as_deref().unwrap_or_default()))
            .collect();

        Ok(sha256_hex(lines.join("\n").as_bytes()))
    }

    /// Puts every file back as it was before the first write.
    ///
    /// # Errors
    ///
    /// [`OracleError::Read`] or [`OracleError::Write`] when a file cannot be reached.
    pub fn put_back(&self) -> Result<(), OracleError> {
        for (path, before) in &self.held_at_start {
            if held_bytes(path)? != *before {
                set_content(path, before.as_deref())?;
            }
        }

        Ok(())
    }
}

/// Writes the files of one bless that nothing will put back.
///
/// # Errors
///
/// As [`BlessSession::write`].
pub fn write_blessed_files(files: Vec<BlessedFile>) -> Result<BlessSummary, OracleError> {
    BlessSession::default().write(files)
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

/// Writes `content` to the file at `path`, or deletes the file when there is none.
fn set_content(path: &Utf8Path, content: Option<&[u8]>) -> Result<(), OracleError> {
    let write_error = |source| OracleError::Write {
        path: path.to_owned(),
        source,
    };

    let Some(content) = content else {
        return std::fs::remove_file(path).map_err(write_error);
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

    #[test]
    fn a_session_puts_back_what_its_writes_replaced_added_and_removed() {
        let (_temporary, directory) = directory();
        let mut session = BlessSession::default();

        std::fs::write(directory.join("changed"), "old").unwrap();
        std::fs::write(directory.join("gone"), "old").unwrap();

        session
            .write(vec![
                BlessedFile::written(directory.join("changed"), "first"),
                BlessedFile::written(directory.join("added"), "first"),
                BlessedFile::removed(directory.join("gone")),
            ])
            .unwrap();
        let second = session
            .write(vec![BlessedFile::written(
                directory.join("changed"),
                "second",
            )])
            .unwrap();
        let against_the_start = session.summary().unwrap();

        session.put_back().unwrap();

        assert_eq!(second.changed, 1);
        assert_eq!(
            against_the_start,
            BlessSummary {
                added: 1,
                changed: 1,
                removed: 1,
                unchanged: 0,
            }
        );
        assert_eq!(
            std::fs::read_to_string(directory.join("changed")).unwrap(),
            "old"
        );
        assert_eq!(
            std::fs::read_to_string(directory.join("gone")).unwrap(),
            "old"
        );
        assert!(!directory.join("added").exists());
    }
}
