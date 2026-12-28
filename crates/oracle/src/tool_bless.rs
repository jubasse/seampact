//! The expected files of a bless run for the CLI cases, a transcript, a recorded call or a native
//! tree: what the comparison holds the files to.

use camino::Utf8Path;
use indexmap::IndexMap;
use seampact_js::cmp_utf16;
use seampact_json::{JsonNumber, JsonObject, JsonValue, indented_json};
use serde_json::Value;

use crate::generated_manifest::{manifest_directory, unhashed_manifest_paths};
use crate::native_tree::native_tree_paths;
use crate::stabilized::{stabilized_text, stabilized_written_files};
use crate::tool_run_cli::{STDERR_STREAM, STDOUT_STREAM, in_utf16_order};
use crate::ustar_listing::gunzipped_ustar_entries;
use crate::{BlessedFile, RecordedToolFile, Transcript, sha256_hex};

/// The extension of a written archive, whose entries the expected files list.
const TARBALL_EXTENSION: &str = "tgz";

/// The `cli/transcript.json` of a command that ran in `root`.
///
/// # Errors
///
/// When a written manifest does not hash its files or a written archive cannot be listed.
pub(crate) fn transcript_text(transcript: &Transcript, root: &Utf8Path) -> Result<String, String> {
    let written = blessed_written_files(&transcript.written, root)?;
    let removed = in_utf16_order(&transcript.removed)
        .into_iter()
        .map(JsonValue::String)
        .collect();
    let stream =
        |name: &str, text: &str| JsonValue::String(stabilized_text(name, text, Some(root)));

    Ok(indented_json(&JsonValue::object([
        ("exit", number(i64::from(transcript.exit))),
        ("stdout", stream(STDOUT_STREAM, &transcript.stdout)),
        ("stderr", stream(STDERR_STREAM, &transcript.stderr)),
        ("written", written),
        ("removed", JsonValue::Array(removed)),
    ])))
}

/// The file of a recorded call with what the replay in `root` gave: the call is kept, `result`
/// (already stable) and the written files are replaced.
///
/// # Errors
///
/// As [`transcript_text`], and when `result` holds a number out of range.
pub(crate) fn recorded_call_text(
    recorded: &RecordedToolFile,
    result: Value,
    written: &IndexMap<String, Vec<u8>>,
    root: &Utf8Path,
) -> Result<String, String> {
    let result = JsonValue::try_from(result).map_err(|error| error.to_string())?;
    let mut members = vec![
        ("function", JsonValue::text(&recorded.call.function)),
        ("args", JsonValue::Array(recorded.call.args.clone())),
        ("result", result),
    ];

    if !written.is_empty() {
        members.push(("written", blessed_written_files(written, root)?));
    }

    if let Some(step) = recorded.step {
        let step = i64::try_from(step).map_err(|error| error.to_string())?;

        members.push(("step", number(step)));
    }

    Ok(indented_json(&JsonValue::object(members)))
}

/// The tree of a native case in `tree_directory`: each file written under `root` in its stable
/// form, and the deletion of each file of the tree the command no longer writes.
///
/// # Errors
///
/// As [`transcript_text`], and when the tree cannot be listed.
pub(crate) fn native_tree_files(
    tree_directory: &Utf8Path,
    written: &IndexMap<String, Vec<u8>>,
    root: &Utf8Path,
) -> Result<Vec<BlessedFile>, String> {
    let removed = native_tree_paths(tree_directory)
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|path| !written.contains_key(path))
        .map(|path| BlessedFile::removed(tree_directory.join(path)));
    let kept = stable_files_in_order(written, root)?
        .into_iter()
        .map(|(path, bytes)| BlessedFile::written(tree_directory.join(path), bytes));

    Ok(kept.chain(removed).collect())
}

/// The `written` member of a blessed file: each file written under `root`, in path order.
fn blessed_written_files(
    written: &IndexMap<String, Vec<u8>>,
    root: &Utf8Path,
) -> Result<JsonValue, String> {
    let members = stable_files_in_order(written, root)?
        .into_iter()
        .map(|(path, bytes)| {
            let state = written_state(&path, &bytes)?;

            Ok((path, state))
        })
        .collect::<Result<JsonObject, String>>()?;

    Ok(JsonValue::Object(members))
}

/// The files written under `root` as the expected side holds them, in path order, once every
/// written manifest has been checked to hash the files on disk.
pub(crate) fn stable_files_in_order(
    written: &IndexMap<String, Vec<u8>>,
    root: &Utf8Path,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    for (path, bytes) in written {
        let Some(directory) = manifest_directory(path) else {
            continue;
        };
        let unhashed = unhashed_manifest_paths(bytes, &root.join(directory))
            .map_err(|problem| format!("{path}: {problem}"))?;

        if !unhashed.is_empty() {
            return Err(format!(
                "{path} does not hold the hash on disk of {}",
                unhashed.join(", ")
            ));
        }
    }

    let mut files: Vec<(String, Vec<u8>)> = stabilized_written_files(written, root)
        .into_iter()
        .collect();

    files.sort_by(|(left, _), (right, _)| cmp_utf16(left, right));

    Ok(files)
}

/// One written file: its hash, its text when UTF-8 and the entries of an archive.
fn written_state(path: &str, bytes: &[u8]) -> Result<JsonValue, String> {
    let listing = if Utf8Path::new(path).extension() == Some(TARBALL_EXTENSION) {
        let entries =
            gunzipped_ustar_entries(bytes).map_err(|problem| format!("{path}: {problem}"))?;

        Some(JsonValue::try_from(entries).map_err(|error| format!("{path}: {error}"))?)
    } else {
        None
    };
    // The bytes of an archive change with the version inside it, so its hash is its listing's.
    let sha256 = match &listing {
        Some(listing) => sha256_hex(indented_json(listing).as_bytes()),
        None => sha256_hex(bytes),
    };

    let mut members = vec![("sha256", JsonValue::String(sha256))];

    if let Ok(text) = std::str::from_utf8(bytes) {
        members.push(("text", JsonValue::text(text)));
    }

    if let Some(listing) = listing {
        members.push(("ustar", listing));
    }

    Ok(JsonValue::object(members))
}

fn number(value: i64) -> JsonValue {
    JsonValue::Number(JsonNumber::from_i64(value))
}
