//! The client's files: the client module, its runtime and the api index, or every refusal at once.

use std::collections::BTreeSet;

use indexmap::IndexMap;
use seampact_diagnostics::InternalError;
use seampact_family_typescript::{ExportNames, IndexedModule, api_index_source};
use seampact_ir::{ContractIr, UrlForm};
use seampact_js::cmp_utf16;
use seampact_plan::client::{plan_operation, refuse_format_forms};
use seampact_target::{
    ArtefactId, Descriptor, GenerateInput, Generated, GeneratedFile, ImportSpecifierStyle,
    IrLocation, NotGeneratedForm, OperationTypeExports, Refusal, Refused, TargetFailure,
    refuse_inconsistent_ir, refuse_not_generated_yet, refuse_unknown_value_at, without_repeats,
};

use crate::client_module::{
    CLIENT_MODULE, ClientOperation, INDEX_MODULE, MODULE_EXTENSION, RUNTIME_MODULE,
    client_module_source,
};
use crate::describe::client_method_name;
use crate::options::FetchClientOptions;
use crate::refusal_code;
use crate::runtime_module::runtime_module_source;

/// The artefact that switches the client on.
pub const CLIENT_ARTEFACT: ArtefactId = ArtefactId::new("client");

/// The runtime's public names; its plan and call helpers stay private to the client.
const RUNTIME_TYPE_NAMES: [&str; 9] = [
    "CallOptions",
    "CallResult",
    "ClientConfig",
    "ErrorResult",
    "NotModifiedResult",
    "ReplayFlag",
    "SuccessResult",
    "TimedCallOptions",
    "UnexpectedResult",
];
const RUNTIME_VALUE_NAMES: [&str; 1] = ["ContractError"];

/// The client module and its runtime, or every refusal at once: a form the slice does not use is
/// refused by name, never approximated.
///
/// # Errors
///
/// The refusals of every form the client cannot send or read, and [`TargetFailure::Internal`]
/// for a broken invariant of the link.
pub fn generate_client(
    input: &GenerateInput<'_, FetchClientOptions>,
) -> Result<Generated, TargetFailure> {
    if !input.artefacts.is_on(CLIENT_ARTEFACT) {
        return Ok(Generated::default());
    }

    let GenerateInput {
        ir, links, options, ..
    } = input;
    let types_link = links.types.as_ref().ok_or_else(|| {
        InternalError::new("The client target reads the types link, which the link check requires.")
    })?;
    let Descriptor::Types(types_descriptor) = &types_link.descriptor else {
        return Err(InternalError::new(format!(
            "the types link holds a '{}' descriptor",
            types_link.descriptor.kind().as_str()
        ))
        .into());
    };
    let mut refusals: Vec<Refusal> = Vec::new();

    refuse_api_forms(ir, &mut refusals);

    let operations = client_operations(ir, &types_descriptor.operations, &mut refusals)?;
    let unique_refusals = without_repeats(refusals);

    if !unique_refusals.is_empty() {
        return Err(Refused(unique_refusals).into());
    }

    let files = vec![
        GeneratedFile {
            path: format!("{RUNTIME_MODULE}{MODULE_EXTENSION}"),
            contents: runtime_module_source(),
        },
        GeneratedFile {
            path: format!("{CLIENT_MODULE}{MODULE_EXTENSION}"),
            contents: format!(
                "{}\n",
                client_module_source(&operations, types_link, options.error_style)
            ),
        },
        GeneratedFile {
            path: format!("{INDEX_MODULE}{MODULE_EXTENSION}"),
            contents: api_index_source(&indexed_modules(), ImportSpecifierStyle::default()),
        },
    ];

    Ok(Generated {
        files,
        warnings: Vec::new(),
    })
}

fn indexed_modules() -> Vec<IndexedModule> {
    vec![
        IndexedModule::Whole {
            module: CLIENT_MODULE.to_owned(),
            namespace: None,
        },
        IndexedModule::Listed {
            module: RUNTIME_MODULE.to_owned(),
            type_names: RUNTIME_TYPE_NAMES.map(str::to_owned).to_vec(),
            value_names: RUNTIME_VALUE_NAMES.map(str::to_owned).to_vec(),
        },
    ]
}

fn refuse_api_forms(ir: &ContractIr, refusals: &mut Vec<Refusal>) {
    let urls = &ir.api.wire.urls;
    let urls_location = IrLocation::root().below(&["api", "wire", "urls"]);

    match urls {
        UrlForm::Absolute => refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::WireUrlsAbsolute,
            "Absolute URLs",
            &urls_location,
        )),
        UrlForm::Relative => {}
        UrlForm::Unknown(_) => {
            refusals.push(refuse_unknown_value_at(&urls_location, urls.as_str()));
        }
    }

    let mut used_formats: Vec<&str> = ir
        .operations
        .iter()
        .map(|operation| operation.format.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    used_formats.sort_by(|left, right| cmp_utf16(left, right));

    for format_id in used_formats {
        let Some(format) = ir.formats.get(format_id) else {
            refusals.push(refuse_inconsistent_ir(
                seampact_plan::refusal_code::FORMAT_UNRESOLVED,
                &format!("The format '{format_id}' is not declared"),
                &IrLocation::root().below(&["formats", format_id]),
            ));

            continue;
        };

        refusals.extend(refuse_format_forms(format));
    }
}

fn client_operations(
    ir: &ContractIr,
    type_exports: &IndexMap<String, OperationTypeExports>,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<ClientOperation>, TargetFailure> {
    let mut method_names = ExportNames::new(CLIENT_MODULE);
    let mut operations: Vec<ClientOperation> = Vec::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let location = IrLocation::operation_location(index, operation.id.clone());
        let method_name = client_method_name(operation)?;
        let types = type_exports.get(operation.id.as_str());
        let planned = plan_operation(operation, ir, &location, refusals);

        method_names.claim(&method_name, &location.below(&["name"]), refusals);

        let Some(types) = types else {
            refusals.push(refuse_inconsistent_ir(
                refusal_code::LINK_TYPES_OPERATION_MISSING,
                "The types link has no types for this operation",
                &location,
            ));

            continue;
        };

        operations.push(ClientOperation {
            id: operation.id.as_str().to_owned(),
            method_name,
            method: operation.method.as_str().to_owned(),
            path: operation.path.clone(),
            planned,
            types: types.clone(),
        });
    }

    Ok(operations)
}
