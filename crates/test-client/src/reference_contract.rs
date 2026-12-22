use indexmap::{IndexMap, IndexSet};
use seampact_compiler::{PipelineOptions, PipelineResult, compile_workspace};
use seampact_diagnostics::Severity;
use seampact_ir::{ContractIr, Operation};
use seampact_load::{LoadOptions, MemoryReader};
use seampact_test_harness::SuiteProfile;

use crate::client_suite_error::ClientSuiteError;

macro_rules! reference_file {
    ($path:literal) => {
        (
            $path,
            include_str!(concat!("../../../fixtures/reference/", $path)),
        )
    };
}

/// Every file of `fixtures/reference`, so the binary compiles the contract without the repository.
const REFERENCE_FILES: [(&str, &str); 15] = [
    reference_file!("workspace.yaml"),
    reference_file!("shared/base.yaml"),
    reference_file!("shared/schemas.yaml"),
    reference_file!("tasks/api.yaml"),
    reference_file!("tasks/schemas.yaml"),
    reference_file!("tasks/routes/tasks/search.yaml"),
    reference_file!("tasks/examples/search-200.json"),
    reference_file!("tasks-absolute-urls/api.yaml"),
    reference_file!("tasks-devices/api.yaml"),
    reference_file!("tasks-optional-auth/api.yaml"),
    reference_file!("tasks-paging/api.yaml"),
    reference_file!("tasks-responses/api.yaml"),
    reference_file!("tasks-service/api.yaml"),
    reference_file!("tasks-service-writes/api.yaml"),
    reference_file!("tasks-split-sort/api.yaml"),
];

const ENTRY_FILE: &str = "workspace.yaml";

/// The IR of each api of the reference contract, as the run compiles it.
#[derive(Debug)]
pub struct ReferenceContract {
    contracts: IndexMap<String, ContractIr>,
}

impl ReferenceContract {
    /// Compiles the embedded `fixtures/reference` workspace for `profile`.
    ///
    /// # Errors
    ///
    /// The profile is not `default`, or the contract does not compile.
    pub fn compile(profile: &SuiteProfile) -> Result<Self, ClientSuiteError> {
        if *profile != SuiteProfile::Default {
            return Err(ClientSuiteError::UnservedProfile(profile.clone()));
        }

        let reader = MemoryReader::new(
            REFERENCE_FILES
                .iter()
                .map(|&(path, text)| (path.to_owned(), text.to_owned())),
        );
        let result = compile_workspace(&PipelineOptions {
            load: LoadOptions {
                reader: &reader,
                entry: ENTRY_FILE,
            },
            imports: &IndexMap::default(),
        })?;

        refuse_errors(&result)?;

        let contracts = result
            .apis
            .into_iter()
            .filter_map(|api| api.ir.map(|ir| (api.api, ir)))
            .collect();

        Ok(Self { contracts })
    }

    /// Whether the reference contract has an api of this name.
    #[must_use]
    pub fn has_api(&self, api: &str) -> bool {
        self.contracts.contains_key(api)
    }

    /// The contract of `api` and its operation `operation`.
    ///
    /// # Errors
    ///
    /// The contract has no such operation.
    pub fn operation(
        &self,
        api: &str,
        operation: &str,
    ) -> Result<(&ContractIr, &Operation), ClientSuiteError> {
        self.contracts
            .get(api)
            .and_then(|contract| {
                contract
                    .operations
                    .iter()
                    .find(|candidate| candidate.id.as_str() == operation)
                    .map(|found| (contract, found))
            })
            .ok_or_else(|| ClientSuiteError::UnknownOperation {
                api: api.to_owned(),
                operation: operation.to_owned(),
            })
    }
}

fn refuse_errors(result: &PipelineResult) -> Result<(), ClientSuiteError> {
    let messages: IndexSet<String> = result
        .diagnostics
        .iter()
        .chain(result.apis.iter().flat_map(|api| &api.diagnostics))
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| format!("{}: {}", diagnostic.rule, diagnostic.message))
        .collect();

    if messages.is_empty() {
        return Ok(());
    }

    let messages: Vec<String> = messages.into_iter().collect();

    Err(ClientSuiteError::ReferenceDiagnostics(messages.join("; ")))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use camino::{Utf8Path, Utf8PathBuf};

    use super::*;

    fn collect_files(root: &Utf8Path, directory: &Utf8Path, files: &mut Vec<String>) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = Utf8PathBuf::from_path_buf(entry.unwrap().path()).unwrap();

            if path.is_dir() {
                collect_files(root, &path, files);
            } else {
                files.push(path.strip_prefix(root).unwrap().to_string());
            }
        }
    }

    #[test]
    fn every_file_of_the_reference_workspace_is_embedded() {
        let root = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reference");
        let mut on_disk = Vec::new();

        collect_files(&root, &root, &mut on_disk);
        on_disk.sort();

        let mut embedded: Vec<String> = REFERENCE_FILES
            .iter()
            .map(|(path, _)| (*path).to_owned())
            .collect();

        embedded.sort();

        assert_eq!(embedded, on_disk);
    }
}
