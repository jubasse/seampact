//! Every file a run fails on, with its mismatch kinds and the lines around its first mismatch,
//! listed per fixture for `cargo xtask oracle --all-mismatches`.

use std::fmt::{self, Write as _};

use crate::{FirstFailure, MismatchKind};

/// The most failing files listed for one fixture; the others are counted.
pub const MAX_FILES_PER_CASE: usize = 10;

/// The most context lines listed for one side of one file; the others are counted.
pub const MAX_CONTEXT_LINES_PER_FILE: usize = 5;

/// One file with a mismatch no difference accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailingFile {
    /// Its first mismatch, with the lines around it.
    pub first: FirstFailure,
    /// How many mismatches the file has.
    pub mismatches: usize,
    /// The kinds of its mismatches, each once, in order of appearance.
    pub kinds: Vec<MismatchKind>,
}

/// The failing files of a run, in run order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FailingFiles {
    files: Vec<FailingFile>,
}

impl FailingFiles {
    /// Notes one mismatch of `file`: the first of a file builds its [`FirstFailure`] with
    /// `first`, the next ones only count.
    pub(crate) fn note(
        &mut self,
        fixture: &str,
        file: &str,
        kind: MismatchKind,
        first: impl FnOnce() -> FirstFailure,
    ) {
        if let Some(last) = self.files.last_mut()
            && last.first.fixture == fixture
            && last.first.file == file
        {
            last.mismatches += 1;

            if !last.kinds.contains(&kind) {
                last.kinds.push(kind);
            }

            return;
        }

        self.files.push(FailingFile {
            first: first(),
            mismatches: 1,
            kinds: vec![kind],
        });
    }

    /// Appends the files of `later`, a run that came after this one; a file that continues the
    /// last one here is counted into it, as [`Self::note`] does.
    pub(crate) fn absorb(&mut self, later: Self) {
        for file in later.files {
            match self.files.last_mut() {
                Some(last)
                    if last.first.fixture == file.first.fixture
                        && last.first.file == file.first.file =>
                {
                    last.mismatches += file.mismatches;

                    for kind in file.kinds {
                        if !last.kinds.contains(&kind) {
                            last.kinds.push(kind);
                        }
                    }
                }
                _ => self.files.push(file),
            }
        }
    }

    /// The failing files, in run order.
    #[must_use]
    pub fn files(&self) -> &[FailingFile] {
        &self.files
    }

    /// Whether no file fails.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

impl fmt::Display for FailingFiles {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut listed_for_fixture = 0;
        let mut previous_fixture: Option<&str> = None;
        let mut hidden = 0;

        for file in &self.files {
            let fixture = file.first.fixture.as_str();

            if previous_fixture != Some(fixture) {
                write_hidden(formatter, hidden)?;

                hidden = 0;
                listed_for_fixture = 0;
                previous_fixture = Some(fixture);

                writeln!(formatter, "failing fixture: {fixture}")?;
            }

            if listed_for_fixture == MAX_FILES_PER_CASE {
                hidden += 1;

                continue;
            }

            listed_for_fixture += 1;

            write_file(formatter, file)?;
        }

        write_hidden(formatter, hidden)
    }
}

fn write_hidden(formatter: &mut fmt::Formatter<'_>, hidden: usize) -> fmt::Result {
    if hidden == 0 {
        return Ok(());
    }

    writeln!(formatter, "  {hidden} more files")
}

fn write_file(formatter: &mut fmt::Formatter<'_>, file: &FailingFile) -> fmt::Result {
    let kinds: Vec<&str> = file.kinds.iter().map(|kind| kind.as_str()).collect();

    let noun = if file.mismatches == 1 {
        "mismatch"
    } else {
        "mismatches"
    };

    writeln!(
        formatter,
        "  {}: {} {noun} ({})",
        file.first.file,
        file.mismatches,
        kinds.join(", ")
    )?;

    writeln!(formatter, "    first: {}", file.first.summary)?;

    write_side(formatter, "expected", &file.first.expected_context)?;
    write_side(formatter, "actual", &file.first.actual_context)
}

fn write_side(formatter: &mut fmt::Formatter<'_>, side: &str, lines: &[String]) -> fmt::Result {
    if lines.is_empty() {
        return Ok(());
    }

    let mut text = String::new();

    for line in lines.iter().take(MAX_CONTEXT_LINES_PER_FILE) {
        writeln!(text, "      {line}")?;
    }

    if lines.len() > MAX_CONTEXT_LINES_PER_FILE {
        writeln!(
            text,
            "      {} more lines",
            lines.len() - MAX_CONTEXT_LINES_PER_FILE
        )?;
    }

    write!(formatter, "    {side}:\n{text}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(fixture: &str, file: &str) -> FirstFailure {
        FirstFailure {
            fixture: fixture.to_owned(),
            file: file.to_owned(),
            pointer: Some("/a".to_owned()),
            summary: "the value at /a differs".to_owned(),
            expected_context: vec!["     1 {".to_owned(), "     2   \"a\": 1".to_owned()],
            actual_context: vec!["     1 {".to_owned(), "     2   \"a\": 2".to_owned()],
        }
    }

    #[test]
    fn a_file_is_listed_once_with_its_kinds_and_a_fixture_past_the_cap_counts_the_rest() {
        let mut files = FailingFiles::default();

        files.note("one", "ir.json", MismatchKind::Value, || {
            failure("one", "ir.json")
        });
        files.note("one", "ir.json", MismatchKind::Added, || {
            failure("one", "ir.json")
        });
        files.note("one", "ir.json", MismatchKind::Value, || {
            failure("one", "ir.json")
        });

        for index in 0..MAX_FILES_PER_CASE + 2 {
            let name = format!("f{index}.json");

            files.note("two", &name, MismatchKind::Text, || failure("two", &name));
        }

        let listing = files.to_string();

        assert!(
            listing.contains("  ir.json: 3 mismatches (value, added)"),
            "{listing}"
        );
        assert!(listing.contains("failing fixture: two"), "{listing}");
        assert!(listing.contains("  2 more files"), "{listing}");
        assert!(!listing.contains("f11.json"), "{listing}");
        assert_eq!(files.files().len(), MAX_FILES_PER_CASE + 3);
    }

    #[test]
    fn a_run_that_continues_the_last_file_is_counted_into_it() {
        let mut earlier = FailingFiles::default();
        let mut later = FailingFiles::default();

        earlier.note("one", "ir.json", MismatchKind::Value, || {
            failure("one", "ir.json")
        });
        earlier.note("one", "ir.json", MismatchKind::Added, || {
            failure("one", "ir.json")
        });
        later.note("one", "ir.json", MismatchKind::Added, || {
            failure("one", "ir.json")
        });
        later.note("one", "ir.json", MismatchKind::Removed, || {
            failure("one", "ir.json")
        });
        later.note("two", "ir.json", MismatchKind::Value, || {
            failure("two", "ir.json")
        });

        earlier.absorb(later);

        let files = earlier.files();

        assert_eq!(files.len(), 2, "{earlier}");
        assert_eq!(files[0].mismatches, 4);
        assert_eq!(
            files[0].kinds,
            vec![
                MismatchKind::Value,
                MismatchKind::Added,
                MismatchKind::Removed
            ]
        );
        assert_eq!(files[1].first.fixture, "two");
    }

    #[test]
    fn context_lines_past_the_cap_are_counted() {
        let mut long = failure("one", "ir.json");

        long.expected_context = (0..MAX_CONTEXT_LINES_PER_FILE + 3)
            .map(|index| format!("line {index}"))
            .collect();

        let mut files = FailingFiles::default();

        files.note("one", "ir.json", MismatchKind::Value, || long);

        assert!(files.to_string().contains("3 more lines"), "{files}");
    }
}
