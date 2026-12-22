//! The msw files: the mocks module, its runtime and the api index, or every refusal at once.
//!
//! The handlers answer what the fetch client reads, so a form the client refuses is refused here
//! too, and a form the mock cannot write is refused by name.

use indexmap::IndexMap;
use seampact_diagnostics::InternalError;
use seampact_family_typescript::{
    INDEX_MODULE, IndexedModule, api_index_source, module_path, operation_identifier,
};
use seampact_ir::{ContractIr, UrlForm};
use seampact_js::cmp_utf16;
use seampact_plan::client::{plan_operation, refuse_format_forms};
use seampact_plan::headers::identity_response_header_refusals;
use seampact_plan::refusal_code::NAMES_COLLISION;
use seampact_plan::routes::{RefusedSegment, RouterSyntax, refuse_router_segments};
use seampact_target::{
    ArtefactId, GenerateInput, Generated, GeneratedFile, IrLocation, NoOptions, NotGeneratedForm,
    OperationTypeExports, Refusal, Refused, TargetFailure, refuse_inconsistent_ir,
    refuse_not_generated_yet, types_descriptor_of, without_repeats,
};

use crate::error_writings::error_writings_of;
use crate::mock_path::unescapable_segment_refusals;
use crate::mock_plan::{mock_plan_of, refuse_missing_types};
use crate::mocks_module::{
    HANDLERS_MEMBER, MOCKS_MODULE, MockedOperation, RUNTIME_MODULE, mocks_module_source,
};
use crate::runtime_module::runtime_module_source;

/// The artefact that switches the handlers on.
pub const HANDLERS_ARTEFACT: ArtefactId = ArtefactId::new("handlers");

/// The runtime's public names; its writing helpers stay private to the handlers.
const RUNTIME_TYPE_NAMES: [&str; 8] = [
    "MockAnswer",
    "MockConfig",
    "MockErrorArguments",
    "MockReplyInit",
    "MockRequest",
    "MockResolver",
    "MockSuccessArguments",
    "OperationMocks",
];
const RUNTIME_VALUE_NAMES: [&str; 1] = ["MissingMockReply"];

/// The segments a router cannot read as the contract writes them that matter to the mocks: one
/// that mixes a placeholder with literal text.
const MIXED_SEGMENTS: RouterSyntax = RouterSyntax {
    refused_segments: &[RefusedSegment::Mixed],
};

/// The mocks module and its runtime, or every refusal at once. The handlers answer what the
/// fetch client reads, so a form the client refuses is refused here too, and a form the mock
/// cannot write is refused by name.
///
/// # Errors
///
/// The refusals of every form the mocks cannot answer, and [`TargetFailure::Internal`] for a
/// broken invariant of the link.
pub fn generate_mocks(input: &GenerateInput<'_, NoOptions>) -> Result<Generated, TargetFailure> {
    if !input.artefacts.is_on(HANDLERS_ARTEFACT) {
        return Ok(Generated::default());
    }

    let GenerateInput { ir, links, .. } = input;
    let types_link = links.types.as_ref().ok_or_else(|| {
        InternalError::new("The msw target reads the types link, which the link check requires.")
    })?;
    let types_descriptor = types_descriptor_of(types_link)?;
    let mut refusals: Vec<Refusal> = refuse_router_segments(ir, &MIXED_SEGMENTS);

    refusals.extend(unescapable_segment_refusals(ir));

    refuse_api_forms(ir, &mut refusals);

    let operations = mocked_operations(ir, &types_descriptor.operations, &mut refusals)?;
    let plans: Vec<_> = operations.iter().map(|operation| &operation.plan).collect();
    let error_writings = error_writings_of(ir, &plans, &mut refusals);
    let unique_refusals = without_repeats(refusals);

    if !unique_refusals.is_empty() {
        return Err(Refused(unique_refusals).into());
    }

    let files = vec![
        GeneratedFile {
            path: module_path(RUNTIME_MODULE),
            contents: runtime_module_source(),
        },
        GeneratedFile {
            path: module_path(MOCKS_MODULE),
            contents: format!(
                "{}\n",
                mocks_module_source(
                    &operations,
                    &error_writings,
                    types_link,
                    input.import_specifiers
                )
            ),
        },
        GeneratedFile {
            path: module_path(INDEX_MODULE),
            contents: api_index_source(&indexed_modules(), input.import_specifiers),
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
            module: MOCKS_MODULE.to_owned(),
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
    if !matches!(ir.api.wire.urls, UrlForm::Relative) {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::WireUrlsAbsolute,
            "Absolute URLs",
            &IrLocation::root().below(&["api", "wire", "urls"]),
        ));
    }

    let mut used_formats: Vec<&str> = ir
        .operations
        .iter()
        .map(|operation| operation.format.as_str())
        .collect();

    used_formats.sort_by(|left, right| cmp_utf16(left, right));
    used_formats.dedup();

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

fn mocked_operations(
    ir: &ContractIr,
    type_exports: &IndexMap<String, OperationTypeExports>,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<MockedOperation>, TargetFailure> {
    let mut operations: Vec<MockedOperation> = Vec::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let location = IrLocation::operation_location(index, operation.id.clone());
        let member = operation_identifier(operation)?;
        let types = type_exports.get(operation.id.as_str());
        let planned = plan_operation(operation, ir, &location, refusals);

        refusals.extend(identity_response_header_refusals(ir, operation));

        let plan = mock_plan_of(operation, &member, &planned, ir, &location, refusals)?;

        if member == HANDLERS_MEMBER {
            refusals.push(
                Refusal::new(
                    NAMES_COLLISION,
                    format!(
                        "The operation's mock member '{member}' is the name of the list of every default handler."
                    ),
                    "Rename the operation in the contract.",
                )
                .with_member(location.below(&["name"]).member)
                .with_operation(Some(operation.id.clone())),
            );
        }

        let Some(types) = types else {
            refusals.push(refuse_missing_types(&location));

            continue;
        };

        operations.push(MockedOperation {
            member,
            plan,
            types: types.clone(),
        });
    }

    Ok(operations)
}
