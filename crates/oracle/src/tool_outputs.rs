//! The files of one tool case on both sides, and their mismatches in the format each file has.

use camino::Utf8Path;
use indexmap::IndexMap;
use seampact_json::{JsonValue, indented_json};
use serde_json::Value;

use crate::compare::{Mismatch, MismatchKind, only_in_one, text_mismatches};
use crate::stabilized::stabilized_text;
use crate::tool_compare::{line_mismatches, unparsable};
use crate::{BlessedFile, OracleError};

/// How the mismatches of a tool output file are named; every format compares exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputFormat {
    /// JSON values, by their pointer.
    Json,
    /// Any other text, line by line.
    Lines,
}

/// One tool output file: its name under the case's expected directory and its text.
#[derive(Debug, Clone)]
pub(crate) struct NamedOutput {
    pub(crate) name: String,
    pub(crate) format: OutputFormat,
    pub(crate) text: String,
}

/// One compared file and its mismatches, with both texts for the failure's context.
#[derive(Debug, Clone)]
pub(crate) struct ComparedOutput {
    pub(crate) name: String,
    pub(crate) mismatches: Vec<Mismatch>,
    pub(crate) expected_text: Option<String>,
    pub(crate) actual_text: Option<String>,
}

/// What one tool case gave.
#[derive(Debug, Clone)]
pub(crate) enum CaseOutcome {
    NotPorted,
    InternalError(String),
    Compared(Vec<ComparedOutput>),
    /// The expected files of a bless run.
    Blessed(Vec<BlessedFile>),
}

/// The file `name` below `case_directory`, when it exists.
///
/// # Errors
///
/// When the file exists and cannot be read.
pub(crate) fn expected_output(
    case_directory: &Utf8Path,
    name: &str,
    format: OutputFormat,
) -> Result<Option<NamedOutput>, OracleError> {
    let path = case_directory.join(name);

    if !path.is_file() {
        return Ok(None);
    }

    let text = std::fs::read_to_string(&path).map_err(|source| OracleError::Read {
        path: path.clone(),
        source,
    })?;

    Ok(Some(NamedOutput {
        name: name.to_owned(),
        format,
        text,
    }))
}

/// A JSON output the subject gave, written as the oracle writes JSON files.
pub(crate) fn json_output(name: String, value: &JsonValue) -> NamedOutput {
    NamedOutput {
        name,
        format: OutputFormat::Json,
        text: indented_json(value),
    }
}

/// Every file of both sides compared by name: a file on one side only is a mismatch at the root.
///
/// # Errors
///
/// When an expected file is not in its format: the path names it.
pub(crate) fn compare_outputs(
    case_directory: &Utf8Path,
    expected: Vec<NamedOutput>,
    actual: Vec<NamedOutput>,
) -> Result<Vec<ComparedOutput>, OracleError> {
    let mut actual_by_name = stabilized_by_name(actual);
    let mut compared = Vec::new();

    for expected_output in expected {
        let invalid = |problem: String| OracleError::Shape {
            path: case_directory.join(&expected_output.name),
            problem,
        };

        let actual_output = actual_by_name.shift_remove(&expected_output.name);
        let mismatches = if let Some(actual_output) = &actual_output {
            file_mismatches(
                expected_output.format,
                &expected_output.text,
                &actual_output.text,
            )
            .map_err(invalid)?
        } else {
            let whole =
                whole_value(expected_output.format, &expected_output.text).map_err(invalid)?;

            vec![only_in_one(String::new(), MismatchKind::Removed, &whole)]
        };

        compared.push(ComparedOutput {
            name: expected_output.name,
            mismatches,
            expected_text: Some(expected_output.text),
            actual_text: actual_output.map(|output| output.text),
        });
    }

    for (name, actual_output) in actual_by_name {
        let mismatch = match whole_value(actual_output.format, &actual_output.text) {
            Ok(whole) => only_in_one(String::new(), MismatchKind::Added, &whole),
            Err(_) => unparsable(),
        };

        compared.push(ComparedOutput {
            name,
            mismatches: vec![mismatch],
            expected_text: None,
            actual_text: Some(actual_output.text),
        });
    }

    Ok(compared)
}

/// What a bless run writes below `case_directory`: every actual output, and the deletion of each
/// expected one the run no longer produces.
pub(crate) fn blessed_outputs(
    case_directory: &Utf8Path,
    expected: Vec<NamedOutput>,
    actual: Vec<NamedOutput>,
) -> Vec<BlessedFile> {
    let actual_by_name = stabilized_by_name(actual);
    let removed: Vec<BlessedFile> = expected
        .into_iter()
        .filter(|output| !actual_by_name.contains_key(&output.name))
        .map(|output| BlessedFile::removed(case_directory.join(output.name)))
        .collect();

    actual_by_name
        .into_values()
        .map(|output| BlessedFile::written(case_directory.join(output.name), output.text))
        .chain(removed)
        .collect()
}

fn stabilized_by_name(outputs: Vec<NamedOutput>) -> IndexMap<String, NamedOutput> {
    outputs
        .into_iter()
        .map(|mut output| {
            output.text = stabilized_text(&output.name, &output.text, None);

            (output.name.clone(), output)
        })
        .collect()
}

/// The mismatches below `prefix`: each pointer is prefixed, a text-only mismatch kept as it is.
pub(crate) fn below(prefix: &str, mismatches: Vec<Mismatch>) -> Vec<Mismatch> {
    mismatches
        .into_iter()
        .map(|mismatch| Mismatch {
            pointer: mismatch.pointer.map(|pointer| format!("{prefix}{pointer}")),
            ..mismatch
        })
        .collect()
}

fn file_mismatches(
    format: OutputFormat,
    expected_text: &str,
    actual_text: &str,
) -> Result<Vec<Mismatch>, String> {
    match format {
        OutputFormat::Json => {
            text_mismatches(expected_text, actual_text).map_err(|error| error.to_string())
        }
        OutputFormat::Lines => Ok(line_mismatches(expected_text, actual_text)),
    }
}

fn whole_value(format: OutputFormat, text: &str) -> Result<Value, String> {
    match format {
        OutputFormat::Json => serde_json::from_str(text).map_err(|error| error.to_string()),
        OutputFormat::Lines => Ok(Value::String(text.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type MismatchAt<'output> = (Option<&'output str>, MismatchKind);

    fn lines(name: &str, text: &str) -> NamedOutput {
        NamedOutput {
            name: name.to_owned(),
            format: OutputFormat::Lines,
            text: text.to_owned(),
        }
    }

    #[test]
    fn a_file_on_one_side_only_is_one_mismatch_at_the_root() {
        let compared = compare_outputs(
            Utf8Path::new("case"),
            vec![
                lines("kept.txt", "a\nb\n"),
                lines("expected-only.txt", "x\n"),
            ],
            vec![lines("kept.txt", "a\nc\n"), lines("actual-only.txt", "y\n")],
        )
        .unwrap();

        let summary: Vec<(&str, Vec<MismatchAt<'_>>)> = compared
            .iter()
            .map(|output| {
                let mismatches = output
                    .mismatches
                    .iter()
                    .map(|mismatch| (mismatch.pointer.as_deref(), mismatch.kind))
                    .collect();

                (output.name.as_str(), mismatches)
            })
            .collect();

        assert_eq!(
            summary,
            vec![
                ("kept.txt", vec![(Some("/1"), MismatchKind::Value)]),
                ("expected-only.txt", vec![(Some(""), MismatchKind::Removed)]),
                ("actual-only.txt", vec![(Some(""), MismatchKind::Added)]),
            ]
        );
    }

    #[test]
    fn a_bless_writes_the_actual_files_and_removes_those_no_longer_produced() {
        let blessed = blessed_outputs(
            Utf8Path::new("case"),
            vec![lines("kept.txt", "a\n"), lines("expected-only.txt", "x\n")],
            vec![lines("kept.txt", "b\n")],
        );

        assert_eq!(
            blessed,
            vec![
                BlessedFile::written("case/kept.txt".into(), "b\n"),
                BlessedFile::removed("case/expected-only.txt".into()),
            ]
        );
    }

    #[test]
    fn mismatches_below_a_field_keep_their_kind_under_the_prefix() {
        let moved = below("/stdout", line_mismatches("a\n", "b\n"));

        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].pointer.as_deref(), Some("/stdout/0"));
        assert_eq!(moved[0].kind, MismatchKind::Value);
    }
}
