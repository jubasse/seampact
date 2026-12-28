//! The manifest of a generated directory: the hashes it holds against the bytes on disk.

use camino::Utf8Path;
use serde_json::Value;

use crate::tool_compare::sha256_hex;

/// The manifest every output directory of a generated write holds. Copied from the writer on
/// purpose: the oracle stays independent of the code under test.
pub const GENERATED_MANIFEST_FILE: &str = ".seampact-manifest.json";

/// The directory of a manifest path, `None` when `path` is no manifest.
#[must_use]
pub(crate) fn manifest_directory(path: &str) -> Option<&str> {
    if path == GENERATED_MANIFEST_FILE {
        return Some("");
    }

    path.strip_suffix(GENERATED_MANIFEST_FILE)?
        .strip_suffix('/')
}

/// The listed paths whose `source` or `sha256` is not the hash of the file now in `directory`.
///
/// # Errors
///
/// When the manifest is no JSON.
pub(crate) fn unhashed_manifest_paths(
    manifest_text: &[u8],
    directory: &Utf8Path,
) -> Result<Vec<String>, String> {
    let manifest: Value = serde_json::from_slice(manifest_text)
        .map_err(|error| format!("the manifest is no JSON: {error}"))?;
    let files = manifest
        .get("files")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();

    Ok(files
        .iter()
        .filter(|file| !holds_hash_on_disk(file, directory))
        .map(|file| text_member(file, "path").unwrap_or_default().to_owned())
        .collect())
}

/// Whether the `source` and `sha256` of one manifest entry are the hash of its file on disk.
fn holds_hash_on_disk(file: &Value, directory: &Utf8Path) -> bool {
    let on_disk = text_member(file, "path")
        .and_then(|path| std::fs::read(directory.join(path)).ok())
        .map(|bytes| sha256_hex(&bytes));

    on_disk.is_some_and(|on_disk| {
        ["source", "sha256"]
            .into_iter()
            .all(|member| text_member(file, member) == Some(on_disk.as_str()))
    })
}

fn text_member<'value>(value: &'value Value, member: &str) -> Option<&'value str> {
    value.get(member).and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_path_names_its_directory() {
        assert_eq!(manifest_directory(GENERATED_MANIFEST_FILE), Some(""));
        assert_eq!(
            manifest_directory("out/api/.seampact-manifest.json"),
            Some("out/api")
        );
        assert_eq!(manifest_directory("out/a.seampact-manifest.json"), None);
        assert_eq!(manifest_directory("out/a.ts"), None);
    }

    #[test]
    fn a_listed_file_with_another_hash_or_no_file_is_named() {
        let temporary = tempfile::tempdir().unwrap();
        let directory = Utf8Path::from_path(temporary.path()).unwrap();

        std::fs::write(directory.join("a.ts"), "a").unwrap();

        let hash = sha256_hex(b"a");
        let manifest = format!(
            "{{\"files\": [{{\"path\": \"a.ts\", \"source\": \"{hash}\", \"sha256\": \"{hash}\"}}, \
             {{\"path\": \"a.ts\", \"source\": \"{hash}\", \"sha256\": \"0\"}}, \
             {{\"path\": \"b.ts\", \"source\": \"{hash}\", \"sha256\": \"{hash}\"}}]}}"
        );

        assert_eq!(
            unhashed_manifest_paths(manifest.as_bytes(), directory).unwrap(),
            ["a.ts", "b.ts"]
        );
    }
}
