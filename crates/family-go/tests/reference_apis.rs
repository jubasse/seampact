//! Every api of the reference contract on the Go family: served whole, and then compiled by `go/familytest`, or
//! refused operation by operation.

mod familytest;
mod printed_package;

use std::collections::BTreeMap;
use std::fs;

use seampact_family_go::ServerPackage;
use seampact_target::Refusal;
use seampact_target_testing::{TestResult, reference_ir};

const REFERENCE_DIRECTORY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/golden/reference"
);
const GENERATED_PACKAGES: &str = "github.com/jubasse/seampact/go/familytest/generated/reference";

/// What the family refuses of each api, as `operation: code`; an api with nothing here is served whole.
const REFUSED: [(&str, &[&str]); 9] = [
    (
        "tasks",
        &[
            "listChannels: response.shape.unsupported",
            "listTasks: filteredBy.unsupported",
            "listTasks: response.shape.unsupported",
            "searchTasks: deadline.unsupported",
            "updatePreferences: fieldRight.inputPolicy.strip.unsupported",
        ],
    ),
    (
        "tasksAbsoluteUrls",
        &[
            "api: urls.absolute.unsupported",
            "listNotes: response.shape.unsupported",
        ],
    ),
    ("tasksDevices", &[]),
    ("tasksOptionalAuth", &[]),
    (
        "tasksPaging",
        &[
            "listCapped: response.shape.unsupported",
            "listChanges: response.shape.unsupported",
            "listEvents: response.shape.unsupported",
            "listNotes: response.shape.unsupported",
        ],
    ),
    ("tasksResponses", &[]),
    (
        "tasksService",
        &[
            "getTask: deadline.unsupported",
            "getTask: relays.unsupported",
        ],
    ),
    (
        "tasksServiceWrites",
        &[
            "createTask: deadline.unsupported",
            "createTask: relays.unsupported",
        ],
    ),
    (
        "tasksSplitSort",
        &[
            "api: paging.sort.style.unsupported",
            "listNotes: response.shape.unsupported",
        ],
    ),
];

/// The names of the apis the reference contract has.
fn reference_apis() -> TestResult<Vec<String>> {
    let mut apis = Vec::new();

    for entry in fs::read_dir(REFERENCE_DIRECTORY)? {
        let name = entry?.file_name();
        let name = name.to_str().ok_or("a file name is no text")?;

        if let Some(api) = name.strip_suffix(".ir.json") {
            apis.push(api.to_owned());
        }
    }

    apis.sort_unstable();

    Ok(apis)
}

/// Each refusal as `operation: code`, sorted; one of the api itself has `api` for its operation.
fn operation_codes(refusals: &[Refusal]) -> Vec<String> {
    let mut codes: Vec<String> = refusals
        .iter()
        .map(|refusal| {
            let operation = refusal
                .operation
                .as_ref()
                .map_or("api", |operation| operation.as_str());

            format!("{operation}: {}", refusal.code.as_str())
        })
        .collect();

    codes.sort_unstable();

    codes
}

#[test]
fn each_reference_api_is_served_whole_or_refused_operation_by_operation() -> TestResult {
    let expected: BTreeMap<String, Vec<String>> = REFUSED
        .iter()
        .map(|(api, codes)| {
            let codes = codes.iter().map(|code| (*code).to_owned()).collect();

            ((*api).to_owned(), codes)
        })
        .collect();
    let mut refused = BTreeMap::new();

    for api in reference_apis()? {
        let package = api.to_lowercase();
        let schemas_path = format!("{GENERATED_PACKAGES}/{package}/schemas");
        let (files, refusals) = printed_package::printed(
            &reference_ir(&api)?,
            ServerPackage {
                name: &package,
                schemas_path: &schemas_path,
            },
        )?;

        if refusals.is_empty() {
            files.assert_committed(&format!("reference/{package}"))?;
        }

        refused.insert(api, operation_codes(&refusals));
    }

    assert_eq!(refused, expected);

    Ok(())
}
