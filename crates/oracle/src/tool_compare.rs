//! The comparisons of tool outputs: texts line by line, written files by hash, text and
//! archive listing.

use std::fmt::Write as _;

use indexmap::IndexMap;
use seampact_json::escape_pointer;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::generated_manifest::manifest_directory;
use crate::ustar_listing::gunzipped_ustar_entries;
use crate::{ExpectedWrittenFile, Mismatch, MismatchKind, value_mismatches};

/// Every line that differs between two texts, each at the pointer `/<line index>`; a line only
/// in one text is `Added` or `Removed`.
#[must_use]
pub fn line_mismatches(expected_text: &str, actual_text: &str) -> Vec<Mismatch> {
    line_mismatches_below("", expected_text, actual_text)
}

fn line_mismatches_below(base: &str, expected_text: &str, actual_text: &str) -> Vec<Mismatch> {
    let expected_lines: Vec<&str> = expected_text.split('\n').collect();
    let actual_lines: Vec<&str> = actual_text.split('\n').collect();
    let longest = expected_lines.len().max(actual_lines.len());

    (0..longest)
        .filter_map(|index| {
            let expected = expected_lines.get(index).copied();
            let actual = actual_lines.get(index).copied();
            let kind = match (expected, actual) {
                (Some(expected), Some(actual)) if expected == actual => return None,
                (Some(_), Some(_)) => MismatchKind::Value,
                (Some(_), None) => MismatchKind::Removed,
                (None, _) => MismatchKind::Added,
            };

            Some(Mismatch {
                pointer: Some(format!("{base}/{index}")),
                kind,
                expected: expected.map(|line| Value::String(line.to_owned())),
                actual: actual.map(|line| Value::String(line.to_owned())),
            })
        })
        .collect()
}

/// The lowercase hexadecimal SHA-256 of `bytes`, as the expected files write it; a deliberate
/// copy of the writer's, so the oracle stays independent of the code under test.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// Every difference between the files expected written and those written, each at the pointer
/// `/<path>`: a path in one side only, then per path the text line by line when both sides have
/// text, else the hash; an archive is compared by its listing. The manifests come last: their hashes
/// only repeat that a file changed, and a report names the first difference.
#[must_use]
pub fn written_mismatches(
    expected: &IndexMap<String, ExpectedWrittenFile>,
    actual: &IndexMap<String, Vec<u8>>,
) -> Vec<Mismatch> {
    let mut mismatches = Vec::new();

    let (manifests, files): (Vec<_>, Vec<_>) = expected
        .iter()
        .partition(|(path, _)| manifest_directory(path).is_some());

    for (path, expected_file) in files.into_iter().chain(manifests) {
        let pointer = format!("/{}", escape_pointer(path));

        let Some(actual_bytes) = actual.get(path) else {
            mismatches.push(only_in_one(pointer, MismatchKind::Removed));

            continue;
        };

        mismatches.extend(file_mismatches(&pointer, expected_file, actual_bytes));
    }

    for path in actual.keys().filter(|path| !expected.contains_key(*path)) {
        mismatches.push(only_in_one(
            format!("/{}", escape_pointer(path)),
            MismatchKind::Added,
        ));
    }

    mismatches
}

fn file_mismatches(
    pointer: &str,
    expected: &ExpectedWrittenFile,
    actual_bytes: &[u8],
) -> Vec<Mismatch> {
    if let Some(expected_entries) = &expected.ustar {
        return listing_mismatches(pointer, expected_entries, actual_bytes);
    }

    let actual_text = std::str::from_utf8(actual_bytes).ok();

    if let (Some(expected_text), Some(actual_text)) = (expected.text.as_deref(), actual_text) {
        return line_mismatches_below(pointer, expected_text, actual_text);
    }

    let actual_sha256 = sha256_hex(actual_bytes);

    if actual_sha256 == expected.sha256 {
        return Vec::new();
    }

    vec![Mismatch {
        pointer: Some(format!("{pointer}/sha256")),
        kind: MismatchKind::Value,
        expected: Some(Value::String(expected.sha256.clone())),
        actual: Some(Value::String(actual_sha256)),
    }]
}

/// The archive's listing against the expected one, each mismatch below `<pointer>/ustar`.
fn listing_mismatches(
    pointer: &str,
    expected_entries: &Value,
    actual_bytes: &[u8],
) -> Vec<Mismatch> {
    let Ok(actual_entries) = gunzipped_ustar_entries(actual_bytes) else {
        return vec![Mismatch {
            pointer: Some(pointer.to_owned()),
            ..unparsable()
        }];
    };

    value_mismatches(expected_entries, &actual_entries)
        .into_iter()
        .map(|mismatch| Mismatch {
            pointer: Some(format!(
                "{pointer}/ustar{}",
                mismatch.pointer.unwrap_or_default()
            )),
            ..mismatch
        })
        .collect()
}

fn only_in_one(pointer: String, kind: MismatchKind) -> Mismatch {
    Mismatch {
        pointer: Some(pointer),
        kind,
        expected: None,
        actual: None,
    }
}

pub(crate) fn unparsable() -> Mismatch {
    Mismatch {
        pointer: None,
        kind: MismatchKind::Unparsable,
        expected: None,
        actual: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_addressed_by_their_index() {
        let mismatches = line_mismatches("a\nb\n", "a\nc\nd\n");

        let pointers: Vec<(Option<&str>, MismatchKind)> = mismatches
            .iter()
            .map(|mismatch| (mismatch.pointer.as_deref(), mismatch.kind))
            .collect();

        assert_eq!(
            pointers,
            [
                (Some("/1"), MismatchKind::Value),
                (Some("/2"), MismatchKind::Value),
                (Some("/3"), MismatchKind::Added),
            ]
        );
    }

    #[test]
    fn a_changed_file_is_named_before_the_manifest_that_hashes_it() {
        let expected_file = |text: &str| ExpectedWrittenFile {
            sha256: sha256_hex(text.as_bytes()),
            text: Some(text.to_owned()),
            ustar: None,
        };
        let manifest_path = "out/.seampact-manifest.json";
        let expected = IndexMap::from([
            (manifest_path.to_owned(), expected_file("old hash")),
            ("out/a.ts".to_owned(), expected_file("old text")),
        ]);
        let written = IndexMap::from([
            (manifest_path.to_owned(), b"new hash".to_vec()),
            ("out/a.ts".to_owned(), b"new text".to_vec()),
        ]);

        let pointers: Vec<Option<String>> = written_mismatches(&expected, &written)
            .into_iter()
            .map(|mismatch| mismatch.pointer)
            .collect();

        assert_eq!(
            pointers,
            [
                Some("/out~1a.ts/0".to_owned()),
                Some("/out~1.seampact-manifest.json/0".to_owned()),
            ]
        );
    }

    #[test]
    fn a_written_text_that_moves_a_blank_line_differs_at_that_line() {
        let written =
            |text: &str| IndexMap::from([("out/a.ts".to_owned(), text.as_bytes().to_vec())]);
        let expected = IndexMap::from([(
            "out/a.ts".to_owned(),
            ExpectedWrittenFile {
                sha256: sha256_hex(b"a\n\nb\n"),
                text: Some("a\n\nb\n".to_owned()),
                ustar: None,
            },
        )]);

        let pointers: Vec<Option<String>> = written_mismatches(&expected, &written("a\nb\n\n"))
            .into_iter()
            .map(|mismatch| mismatch.pointer)
            .collect();

        assert_eq!(
            pointers,
            [
                Some("/out~1a.ts/1".to_owned()),
                Some("/out~1a.ts/2".to_owned()),
            ]
        );
    }
}
