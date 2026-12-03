//! The axios client: the fetch client, sending through the app's axios instance. It provides the
//! same `client` link, so the front targets run over it unchanged.

use seampact_family_typescript::{IndexedModule, api_index_source};
use seampact_target::{
    GenerateInput, Generated, GeneratedFile, ImportSpecifierStyle, TargetFailure, TargetId,
};

use crate::client_module::{INDEX_MODULE, MODULE_EXTENSION};
use crate::fetch_client::{FetchClient, fetch_client_metadata};
use crate::generate::{CLIENT_ARTEFACT, generate_client};
use crate::options::FetchClientOptions;

/// The module of the adapter the generated client imports.
pub const AXIOS_MODULE: &str = "axios";

/// The adapter, written beside the client as is.
const ADAPTER_SOURCE: &str =
    include_str!("../../../packages/targets/codegen-axios/runtime/axios-fetch.ts");

const ADAPTER_EXPORT: &str = "fetchOfAxios";

/// The text of the `axios.ts` the client sends through.
#[must_use]
pub fn axios_module_source() -> String {
    ADAPTER_SOURCE.to_owned()
}

/// The fetch client's files, plus the adapter module and its export from the index: the fetch
/// client refuses what it refuses, and the axios one with it.
///
/// # Errors
///
/// The refusals of the fetch client, and [`TargetFailure::Internal`] for a broken invariant.
pub fn generate_axios_client(
    input: &GenerateInput<'_, FetchClientOptions>,
) -> Result<Generated, TargetFailure> {
    let mut generated = generate_client(input)?;

    if !input.artefacts.is_on(CLIENT_ARTEFACT) {
        return Ok(generated);
    }

    let adapter_export = api_index_source(
        &[IndexedModule::Listed {
            module: AXIOS_MODULE.to_owned(),
            type_names: Vec::new(),
            value_names: vec![ADAPTER_EXPORT.to_owned()],
        }],
        ImportSpecifierStyle::default(),
    );
    let index_path = format!("{INDEX_MODULE}{MODULE_EXTENSION}");

    for file in &mut generated.files {
        if file.path == index_path {
            file.contents.push_str(&adapter_export);
        }
    }

    generated.files.push(GeneratedFile {
        path: format!("{AXIOS_MODULE}{MODULE_EXTENSION}"),
        contents: axios_module_source(),
    });

    Ok(generated)
}

/// The axios target, the instance the registry holds.
pub static AXIOS: FetchClient = FetchClient {
    metadata: fetch_client_metadata(TargetId::new("axios")),
    generate: generate_axios_client,
};
