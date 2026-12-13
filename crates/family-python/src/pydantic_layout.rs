//! The Python names of one api's package on the Pydantic targets, `FastAPI` and Ninja: per
//! operation its request, input parts, results, typed errors, page and scopes, and its handler
//! method; the credentials class of each identity an operation reads, with one attribute per
//! scheme; the endpoints protocol of each resource (an operation without a resource joins its
//! surface's); one exception per error code and the api's contract exception base; and the
//! placement's own names. Two classes of one module taking one name are refused as
//! `name.collision`.

use std::collections::HashSet;

use indexmap::IndexMap;
use seampact_code_model::{NameCase, NameClaims, PYTHON, endpoints_owner, identifier_of};
use seampact_ir::{ContractIr, Operation, ResponseShape};
use seampact_naming::Role;
use seampact_plan::server_forms::{KeptForms, Refusals};
use seampact_target::{CodeLanguage, IrLocation, TargetFailure};

use crate::credentials_classes::identity_credentials;
use crate::operation_layout::{OperationTypeNames, OperationTypesLayout};
use crate::python_names::split_name;

const CONTRACT_SEGMENT: &str = "contract";
const REQUEST_SEGMENT: &str = "request";
const RESULT_SEGMENT: &str = "result";
const PAGE_SEGMENT: &str = "page";
const SCOPES_SEGMENT: &str = "scopes";
const BIND_SEGMENT: &str = "bind";
const HANDLER_FACTORIES_SEGMENTS: [&str; 2] = ["handler", "factories"];
const UNEXPECTED_ERROR_LISTENER_SEGMENTS: [&str; 3] = ["unexpected", "error", "listener"];

/// The names of the operation types of `ir`, the names of its kept errors and operations
/// claimed in one set so two classes of one module never share a name.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn api_layout(
    ir: &ContractIr,
    kept: &KeptForms,
    refusals: &mut Refusals,
) -> Result<OperationTypesLayout, TargetFailure> {
    let mut claims = NameClaims::new(NameCase::Sensitive, CodeLanguage::Python);
    let api_segments = &ir.api.name.segments;
    let at_api = IrLocation::root().below(&["api", "name"]);
    let contract_error = claimed_identifier(
        &mut claims,
        &with_segments(api_segments, &[CONTRACT_SEGMENT]),
        Role::Error,
        "the api's contract error",
        &at_api,
        refusals,
    )?;
    let handler_factories = claimed_identifier(
        &mut claims,
        &with_segments(api_segments, &HANDLER_FACTORIES_SEGMENTS),
        Role::Schema,
        "the api's handler factories",
        &at_api,
        refusals,
    )?;
    let unexpected_error_listener = claimed_identifier(
        &mut claims,
        &with_segments(api_segments, &UNEXPECTED_ERROR_LISTENER_SEGMENTS),
        Role::Schema,
        "the api's unexpected-error listener",
        &at_api,
        refusals,
    )?;
    let mut error_classes: IndexMap<String, String> = IndexMap::new();
    let mut error_factories: IndexMap<String, String> = IndexMap::new();

    for code in &kept.errors {
        let at = IrLocation::error_location(code.as_str());
        let segments = split_name(code.as_str())?;

        if segments.is_empty() {
            refusals.inconsistent(
                "error.code.no-segment",
                &format!("The error code '{code}' yields no name segment"),
                &at,
            );

            continue;
        }

        let class_name = claimed_identifier(
            &mut claims,
            &segments,
            Role::Error,
            &format!("the exception of error '{code}'"),
            &at,
            refusals,
        )?;

        error_classes.insert(code.to_string(), class_name);
        error_factories.insert(
            code.to_string(),
            identifier_of(&PYTHON, &segments, Role::Member, None)?,
        );
    }

    let mut operations: IndexMap<String, OperationTypeNames> = IndexMap::new();
    let mut endpoints_claimed: HashSet<String> = HashSet::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());
        let Some(owner) = endpoints_owner(ir, operation)? else {
            refusals.inconsistent(
                "endpoints.owner.no-segment",
                &format!(
                    "The operation '{}' has no resource or surface that yields a name segment",
                    operation.id
                ),
                &at.below(&["surface"]),
            );

            continue;
        };
        let names = operation_names(
            operation,
            &owner,
            &mut claims,
            &mut endpoints_claimed,
            &at,
            refusals,
        )?;

        operations.insert(operation.id.to_string(), names);
    }

    let credentials = identity_credentials(ir, kept, &mut claims, refusals)?;

    Ok(OperationTypesLayout {
        contract_error,
        handler_factories,
        unexpected_error_listener,
        bind_function: identifier_of(
            &PYTHON,
            &with_segments_before(BIND_SEGMENT, api_segments),
            Role::Operation,
            None,
        )?,
        error_classes,
        error_factories,
        operations,
        credentials,
    })
}

fn operation_names(
    operation: &Operation,
    owner: &[String],
    claims: &mut NameClaims,
    endpoints_claimed: &mut HashSet<String>,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<OperationTypeNames, TargetFailure> {
    let segments = &operation.name.segments;
    let claimant = format!("a type of operation '{}'", operation.id);
    let name_at = at.below(&["name"]);
    let mut responses: IndexMap<i64, String> = IndexMap::new();

    for response in &operation.responses {
        let class_name = identifier_of(&PYTHON, segments, Role::Response, Some(response.status))?;

        claims.claim(
            &class_name,
            &format!(
                "the {} result of operation '{}'",
                response.status, operation.id
            ),
            &name_at,
            refusals,
        );
        responses.insert(response.status, class_name);
    }

    let mut in_root = |extra: &[&str], role: Role| {
        claimed_identifier(
            claims,
            &with_segments(segments, extra),
            role,
            &claimant,
            &name_at,
            refusals,
        )
    };
    let request = in_root(&[REQUEST_SEGMENT], Role::Schema)?;
    let input = in_root(&[], Role::Input)?;
    let result = in_root(&[RESULT_SEGMENT], Role::Schema)?;
    let errors = in_root(&[], Role::Errors)?;
    let paged = operation.paging.is_some()
        && operation
            .responses
            .iter()
            .any(|response| response.shape == ResponseShape::Page);
    let page = if paged {
        Some(in_root(&[PAGE_SEGMENT], Role::Schema)?)
    } else {
        None
    };
    let scopes = if operation.scopes.is_empty() {
        None
    } else {
        Some(in_root(&[SCOPES_SEGMENT], Role::Schema)?)
    };
    let endpoints = identifier_of(&PYTHON, owner, Role::Endpoints, None)?;
    let owner_text = owner.join("-");

    // The operations of one resource share its endpoints protocol: one claim, not one per operation.
    if endpoints_claimed.insert(owner_text.clone()) {
        claims.claim(
            &endpoints,
            &format!("the endpoints protocol of '{owner_text}'"),
            &name_at,
            refusals,
        );
    }

    Ok(OperationTypeNames {
        method: identifier_of(&PYTHON, segments, Role::Operation, None)?,
        request,
        input,
        result,
        errors,
        responses,
        page,
        scopes,
        endpoints,
        owner_attribute: identifier_of(&PYTHON, owner, Role::Member, None)?,
    })
}

/// The Python identifier of `segments` in `role`, claimed in `claims` for `claimant`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the segments give no identifier; a name taken twice is a
/// refusal in `refusals`.
pub fn claimed_identifier(
    claims: &mut NameClaims,
    segments: &[String],
    role: Role,
    claimant: &str,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<String, TargetFailure> {
    let class_name = identifier_of(&PYTHON, segments, role, None)?;

    claims.claim(&class_name, claimant, at, refusals);

    Ok(class_name)
}

fn with_segments(segments: &[String], extra: &[&str]) -> Vec<String> {
    let mut all = segments.to_vec();

    all.extend(extra.iter().map(|word| (*word).to_owned()));

    all
}

fn with_segments_before(first: &str, segments: &[String]) -> Vec<String> {
    let mut all = vec![first.to_owned()];

    all.extend(segments.iter().cloned());

    all
}
