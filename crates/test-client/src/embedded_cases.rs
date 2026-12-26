use camino::{Utf8Path, Utf8PathBuf};
use seampact_json::JsonValue;
use seampact_test_harness::HarnessError;

use crate::client_case::ClientCase;

macro_rules! case_file {
    ($id:literal) => {
        ($id, include_str!(concat!("../cases/", $id, ".json")))
    };
}

/// Every case file of `cases/`, by id, so the binary runs them without the repository.
const CASE_FILES: [(&str, &str); 23] = [
    case_file!("absent-optionals-and-booleans"),
    case_file!("batch-table"),
    case_file!("caller-headers"),
    case_file!("caller-identities"),
    case_file!("create-201"),
    case_file!("deadline-and-trace"),
    case_file!("declared-error-no-params"),
    case_file!("declared-error-params"),
    case_file!("delete-answers-body"),
    case_file!("dot-segment-refused"),
    case_file!("etag-not-modified"),
    case_file!("if-match-passed"),
    case_file!("item-read"),
    case_file!("list-link-cursor"),
    case_file!("malformed-body"),
    case_file!("no-content"),
    case_file!("page-facts-in-body"),
    case_file!("path-segment-encoding"),
    case_file!("query-encoding-date"),
    case_file!("query-encoding-text"),
    case_file!("replayed-write"),
    case_file!("two-success-statuses"),
    case_file!("undeclared-answer"),
];

/// The cases the binary holds, in id order.
///
/// # Errors
///
/// A case file does not follow the format, or its name is not its id.
pub fn embedded_cases() -> Result<Vec<ClientCase>, HarnessError> {
    embedded_case_values()?
        .iter()
        .map(|(path, value)| read_embedded_case(path, value))
        .collect()
}

/// The path and the parsed JSON of each case file, placeholders not filled, in id order.
///
/// # Errors
///
/// A case file is not JSON.
pub fn embedded_case_values() -> Result<Vec<(Utf8PathBuf, JsonValue)>, HarnessError> {
    CASE_FILES
        .iter()
        .map(|&(id, text)| {
            let path = Utf8PathBuf::from(format!("cases/{id}.json"));

            match serde_json::from_str(text) {
                Ok(value) => Ok((path, value)),
                Err(cause) => Err(HarnessError::NotJson { path, cause }),
            }
        })
        .collect()
}

fn read_embedded_case(path: &Utf8Path, value: &JsonValue) -> Result<ClientCase, HarnessError> {
    let case = ClientCase::read(value, path.as_str())?;

    if path.file_stem() != Some(case.header.id.as_str()) {
        return Err(HarnessError::MisnamedCase {
            path: path.to_owned(),
            id: case.header.id,
        });
    }

    Ok(case)
}
