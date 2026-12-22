//! Reads a cases directory: one `<id>.json` per case, in file name order.

use std::fs;

use camino::{Utf8Path, Utf8PathBuf};
use seampact_json::JsonValue;

use crate::{CaseHeader, HarnessError};

const CASE_FILE_SUFFIX: &str = ".json";

/// One case file: its header and the whole case, for the caller to read its body members.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseFile {
    /// The file.
    pub path: Utf8PathBuf,
    /// The header.
    pub header: CaseHeader,
    /// The parsed case, an object.
    pub value: JsonValue,
}

/// The cases of `directory`, each holding no member outside the header and `body_members`.
///
/// # Errors
///
/// The directory holds another file, a file cannot be read or is not JSON, its header is refused,
/// or its name is not its case's id.
pub fn read_case_files(
    directory: &Utf8Path,
    body_members: &[&str],
) -> Result<Vec<CaseFile>, HarnessError> {
    let unreadable = |cause| HarnessError::Unreadable {
        path: directory.to_owned(),
        cause,
    };
    let mut names = Vec::new();

    for entry in directory.read_dir_utf8().map_err(unreadable)? {
        names.push(entry.map_err(unreadable)?.file_name().to_owned());
    }

    names.sort();

    let stray_names: Vec<String> = names
        .iter()
        .filter(|name| !name.ends_with(CASE_FILE_SUFFIX))
        .cloned()
        .collect();

    if !stray_names.is_empty() {
        return Err(HarnessError::StrayFiles {
            directory: directory.to_owned(),
            names: stray_names,
        });
    }

    names
        .iter()
        .map(|name| read_case_file(directory.join(name), body_members))
        .collect()
}

fn read_case_file(path: Utf8PathBuf, body_members: &[&str]) -> Result<CaseFile, HarnessError> {
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(cause) => return Err(HarnessError::Unreadable { path, cause }),
    };
    let value: JsonValue = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(cause) => return Err(HarnessError::NotJson { path, cause }),
    };
    let (header, _) = CaseHeader::read(&value, path.as_str(), body_members)?;

    if path.file_name() != Some(&format!("{}{CASE_FILE_SUFFIX}", header.id)) {
        return Err(HarnessError::MisnamedCase {
            path,
            id: header.id,
        });
    }

    Ok(CaseFile {
        path,
        header,
        value,
    })
}
