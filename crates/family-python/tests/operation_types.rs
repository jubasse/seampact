//! The operations module over the reference contracts, compared with the `operations.py` the 1.x
//! `FastAPI` generator wrote for them (the native oracle trees).

use std::fs;

use indexmap::IndexMap;
use seampact_code_model::{PYTHON, identifier_of, print_source_file};
use seampact_family_python::{
    ApiNames, INPUT_PARTS, NameClaims, OperationTypeNames, OperationTypesInput,
    OperationTypesLayout, api_names, identity_credentials, input_schema_id, operation_types_module,
};
use seampact_ir::{ContractIr, Operation, ResponseShape};
use seampact_naming::{NameSource, Role, SegmentsOptions, SegmentsResult, segments_of};
use seampact_plan::server_forms::{Refusals, handler_headers};
use seampact_target::{TargetFailure, TargetId};
use seampact_target_testing::{TestResult, reference_ir};

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/fastapi"
);
const GENERATED_HEADER_LINE: usize = 1;

fn words(text: &str) -> Result<Vec<String>, TargetFailure> {
    let split = segments_of(text, NameSource::Name, &SegmentsOptions::default())
        .map_err(|error| seampact_diagnostics_error(&error.to_string()))?;

    Ok(match split {
        SegmentsResult::Segments(segments) => segments,
        SegmentsResult::NoSegment => Vec::new(),
    })
}

fn seampact_diagnostics_error(message: &str) -> TargetFailure {
    TargetFailure::Internal(seampact_diagnostics::InternalError::new(message))
}

fn named(segments: &[String], extra: &[&str], role: Role) -> Result<String, TargetFailure> {
    let mut all = segments.to_vec();

    all.extend(extra.iter().map(|word| (*word).to_owned()));

    identifier_of(&PYTHON, &all, role, None)
}

// The layout the 1.x `pydantic_layout.py` builds, for the reference contracts.
fn layout_of(
    ir: &ContractIr,
    refusals: &mut Refusals,
) -> Result<OperationTypesLayout, TargetFailure> {
    let api = &ir.api.name.segments;
    let mut error_classes = IndexMap::new();
    let mut error_factories = IndexMap::new();
    let mut codes: Vec<&str> = ir
        .errors
        .keys()
        .map(seampact_ir::ErrorCode::as_str)
        .collect();

    codes.sort_unstable();

    for code in codes {
        let segments = words(code)?;

        error_classes.insert(code.to_owned(), named(&segments, &[], Role::Error)?);
        error_factories.insert(code.to_owned(), named(&segments, &[], Role::Member)?);
    }

    let mut operations = IndexMap::new();

    for operation in &ir.operations {
        let segments = &operation.name.segments;
        let owner = match &operation.resource {
            Some(resource) => words(&resource.r#type)?,
            None => ir
                .api
                .surfaces
                .get(operation.surface.as_str())
                .map(|surface| surface.name.segments.clone())
                .unwrap_or_default(),
        };
        let mut responses = IndexMap::new();

        for response in &operation.responses {
            responses.insert(
                response.status,
                identifier_of(&PYTHON, segments, Role::Response, Some(response.status))?,
            );
        }

        let paged = operation.paging.is_some()
            && operation
                .responses
                .iter()
                .any(|response| response.shape == ResponseShape::Page);

        operations.insert(
            operation.id.to_string(),
            OperationTypeNames {
                method: named(segments, &[], Role::Operation)?,
                request: named(segments, &["request"], Role::Schema)?,
                input: named(segments, &[], Role::Input)?,
                result: named(segments, &["result"], Role::Schema)?,
                errors: named(segments, &[], Role::Errors)?,
                responses,
                page: if paged {
                    Some(named(segments, &["page"], Role::Schema)?)
                } else {
                    None
                },
                scopes: if operation.scopes.is_empty() {
                    None
                } else {
                    Some(named(segments, &["scopes"], Role::Schema)?)
                },
                endpoints: named(&owner, &[], Role::Endpoints)?,
                owner_attribute: named(&owner, &[], Role::Member)?,
            },
        );
    }

    let kept: Vec<&str> = ir
        .operations
        .iter()
        .map(|operation| operation.id.as_str())
        .collect();
    let mut claims = NameClaims::new("operation types");
    let credentials = identity_credentials(ir, &kept, &mut claims, refusals)?;

    Ok(OperationTypesLayout {
        contract_error: named(api, &["contract"], Role::Error)?,
        error_classes,
        error_factories,
        operations,
        credentials,
    })
}

// The input parts the 1.x `with_input_schemas` adds as object schemas, named by their role.
fn with_input_classes(ir: &ContractIr, names: &mut ApiNames) -> Result<(), TargetFailure> {
    for operation in &ir.operations {
        for (part, role) in INPUT_PARTS
            .iter()
            .zip([Role::Path, Role::Query, Role::Headers])
        {
            if !has_params(operation, part) {
                continue;
            }

            names.schema_classes.insert(
                input_schema_id(operation.id.as_str(), part),
                identifier_of(&PYTHON, &operation.name.segments, role, None)?,
            );
        }
    }

    Ok(())
}

fn has_params(operation: &Operation, part: &str) -> bool {
    match part {
        "path" => !operation.params.path.is_empty(),
        "query" => !operation.params.query.is_empty(),
        _ => !handler_headers(operation).is_empty(),
    }
}

fn assert_operations_match(api: &str, oracle_case: &str) -> TestResult {
    let ir = reference_ir(api)?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let mut names = api_names(&ir, &mut refusals)?;

    with_input_classes(&ir, &mut names)?;

    let layout = layout_of(&ir, &mut refusals)?;
    let file = operation_types_module(
        &OperationTypesInput {
            ir: &ir,
            names: &names,
            layout: &layout,
            request_additions: &IndexMap::new(),
        },
        &mut refusals,
    )?;
    let expected = fs::read_to_string(format!(
        "{ORACLE}/{oracle_case}/generated/api/operations.py"
    ))?;
    let body: Vec<&str> = expected.lines().skip(GENERATED_HEADER_LINE).collect();

    assert!(refusals.is_empty(), "{:?}", refusals.into_refusals());
    assert_eq!(
        print_source_file(&file, &PYTHON),
        format!("{}\n", body.join("\n")),
        "operations of {api}"
    );

    Ok(())
}

#[test]
fn the_operations_of_an_api_with_headers_and_devices_are_the_one_x_module() -> TestResult {
    assert_operations_match("tasksDevices", "tasks-devices")
}

#[test]
fn the_operations_of_the_tasks_api_are_the_one_x_module() -> TestResult {
    assert_operations_match("tasks", "tasks")
}
