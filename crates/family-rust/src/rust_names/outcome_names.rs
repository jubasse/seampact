//! The Rust names of what the handler of an operation receives and answers: its context, successes and errors.

use indexmap::IndexMap;
use seampact_code_model::split_wire_name;
use seampact_ir::{ContractIr, Operation, Response, ResponseShape};
use seampact_naming::Role;
use seampact_plan::is_answered_by_boundary;
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use super::Scope;

/// The field of a response that holds its body.
pub(crate) const BODY_FIELD: &str = "body";

/// The types of what the handler of one operation receives and answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationOutcomeNames {
    /// The struct of the caller and of the resolved scopes.
    pub context: String,
    /// The enum of the successes.
    pub result: String,
    /// The successes the handler answers, by status.
    pub responses: IndexMap<i64, ResponseNames>,
    /// The struct the handler returns for a page, when a success is one.
    pub page: Option<String>,
    /// The enum of the errors.
    pub errors: String,
    /// The variant of each declared error, by code.
    pub error_variants: IndexMap<String, String>,
}

/// The names of one success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseNames {
    /// The struct of its body and its headers.
    pub type_name: String,
    /// Its variant in the enum of the successes.
    pub variant: String,
    /// The field of each header the handler answers, by wire name.
    pub headers: IndexMap<String, String>,
}

pub(super) fn operation_outcome_names(
    operation: &Operation,
    at: &IrLocation,
    types: &mut Scope,
    refusals: &mut Refusals,
) -> Result<Option<OperationOutcomeNames>, TargetFailure> {
    let segments = &operation.name.segments;
    let name_at = at.below(&["name"]);
    let context_segments = [segments.as_slice(), &["context".to_owned()]].concat();
    let context = types.type_name(&context_segments, Role::Schema, name_at.clone(), refusals);
    let result_segments = [segments.as_slice(), &["result".to_owned()]].concat();
    let result = types.type_name(&result_segments, Role::Schema, name_at.clone(), refusals);
    let mut responses = IndexMap::new();

    for (index, response) in operation.responses.iter().enumerate() {
        if is_answered_by_boundary(response) {
            continue;
        }

        let response_at = at.below_index("responses", index);
        let type_name = types.role_name(
            segments.clone(),
            Role::Response,
            Some(response.status),
            response_at.clone(),
            refusals,
        );
        let headers = header_fields(response, &response_at, refusals)?;

        if let Some(type_name) = type_name {
            let names = ResponseNames {
                type_name,
                variant: format!("Status{}", response.status),
                headers,
            };

            responses.insert(response.status, names);
        }
    }

    let page = page_response(operation).and_then(|_| {
        let page_segments = [segments.as_slice(), &["page".to_owned()]].concat();

        types.type_name(&page_segments, Role::Schema, name_at.clone(), refusals)
    });
    let errors = types.type_name(segments, Role::Errors, name_at, refusals);
    let error_variants = error_variants(operation, at, refusals)?;

    let (Some(context), Some(result), Some(errors)) = (context, result, errors) else {
        return Ok(None);
    };

    Ok(Some(OperationOutcomeNames {
        context,
        result,
        responses,
        page,
        errors,
        error_variants,
    }))
}

/// The page success of `operation`, whose table the contract holds; an operation has one.
pub(crate) fn page_response(operation: &Operation) -> Option<&Response> {
    operation.responses.iter().find(|response| {
        response.shape == ResponseShape::Page && !is_answered_by_boundary(response)
    })
}

/// The headers the handler answers, those the boundary writes itself left out.
fn header_fields(
    response: &Response,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut scope = Scope::new("response member");
    let mut fields = IndexMap::new();

    if response.body.is_some() {
        scope.take(BODY_FIELD, at.below(&[BODY_FIELD]), refusals);
    }

    for (index, header) in response.headers.iter().enumerate() {
        if header.derived_from.is_some() {
            continue;
        }

        let segments = split_wire_name(&header.name)?;
        let place = at.below_index("headers", index);

        if let Some(field) =
            scope.member_name(&header.name, segments, Role::Member, place, refusals)?
        {
            fields.insert(header.name.clone(), field);
        }
    }

    Ok(fields)
}

fn error_variants(
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut scope = Scope::new("error code");
    let mut variants = IndexMap::new();

    for (index, error) in operation.errors.iter().enumerate() {
        let code = error.code.as_str();
        let segments = split_wire_name(code)?;
        let place = at.below_index("errors", index);

        if let Some(variant) =
            scope.member_name(code, segments, Role::EnumMember, place, refusals)?
        {
            variants.insert(code.to_owned(), variant);
        }
    }

    Ok(variants)
}

/// The constant that describes each error code of `ir`, by code.
pub(super) fn error_constants(
    ir: &ContractIr,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut scope = Scope::new("error code");
    let mut constants = IndexMap::new();

    for code in ir.errors.keys() {
        let code = code.as_str();
        let segments = split_wire_name(code)?;
        let place = IrLocation::error_location(code);

        if let Some(name) = scope.member_name(code, segments, Role::Member, place, refusals)? {
            constants.insert(code.to_string(), name.to_ascii_uppercase());
        }
    }

    Ok(constants)
}
