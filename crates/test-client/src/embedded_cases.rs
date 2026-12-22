use camino::Utf8PathBuf;
use seampact_json::JsonValue;
use seampact_test_harness::HarnessError;

use crate::client_case::ClientCase;

macro_rules! case_file {
    ($id:literal) => {
        ($id, include_str!(concat!("../cases/", $id, ".json")))
    };
}

/// Every case file of `cases/`, by id, so the binary runs them without the repository.
const CASE_FILES: [(&str, &str); 22] = [
    case_file!("absent-optionals-and-booleans"),
    case_file!("batch-table"),
    case_file!("caller-headers"),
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
    CASE_FILES
        .iter()
        .map(|&(id, text)| read_embedded_case(id, text))
        .collect()
}

fn read_embedded_case(id: &str, text: &str) -> Result<ClientCase, HarnessError> {
    let path = Utf8PathBuf::from(format!("cases/{id}.json"));
    let value: JsonValue = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(cause) => return Err(HarnessError::NotJson { path, cause }),
    };
    let case = ClientCase::read(&value, path.as_str())?;

    if case.header.id != id {
        return Err(HarnessError::MisnamedCase {
            path,
            id: case.header.id,
        });
    }

    Ok(case)
}
