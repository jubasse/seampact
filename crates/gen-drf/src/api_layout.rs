//! The Python names of one api's operation types on the DRF target: per operation its request,
//! input and input parts, scopes, responses, page, errors and result; per resource (or surface,
//! for an operation without one) its handler protocol and the settings key of its handler
//! factory; per error code its exception and its factory method. Every name of the `operations`
//! module is claimed once; a name taken twice is refused, naming both.

use indexmap::IndexMap;
use seampact_code_model::{
    NameCase, NameClaims, PYTHON, endpoints_owner, identifier_of, split_wire_name,
};
use seampact_family_python::{CredentialsNames, identity_credentials};
use seampact_ir::{ContractIr, ErrorCode, Operation};
use seampact_naming::Role;
use seampact_plan::server_forms::{KeptForms, Refusals, handler_headers};
use seampact_target::{CodeLanguage, IrLocation, TargetFailure};

const CONTRACT_ERROR_SUFFIX: &str = "ContractError";
const REQUEST_SEGMENT: &str = "request";
const RESULT_SEGMENT: &str = "result";
const PAGE_SEGMENT: &str = "page";
const SCOPES_SEGMENT: &str = "scopes";

/// A handler protocol (`TasksEndpoints`) and the settings key of its factory (`tasks`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HandlerOwner {
    pub(crate) protocol: String,
    pub(crate) key: String,
}

/// The names of one operation's types and handler method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OperationNames {
    pub(crate) request: String,
    pub(crate) input: String,
    pub(crate) path: Option<String>,
    pub(crate) query: Option<String>,
    pub(crate) headers: Option<String>,
    pub(crate) scopes: Option<String>,
    pub(crate) result: String,
    pub(crate) errors: String,
    pub(crate) page: Option<String>,
    pub(crate) method: String,
    pub(crate) owner: HandlerOwner,
    pub(crate) responses: IndexMap<i64, String>,
}

/// The names of an api's operation types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DrfLayout {
    pub(crate) api_class: String,
    pub(crate) operations: IndexMap<String, OperationNames>,
    pub(crate) owners: IndexMap<Vec<String>, HandlerOwner>,
    pub(crate) error_classes: IndexMap<String, String>,
    pub(crate) error_factories: IndexMap<String, String>,
    pub(crate) credentials: IndexMap<String, CredentialsNames>,
}

/// The names of the operation types of `ir`, each claimed once.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub(crate) fn api_layout(
    ir: &ContractIr,
    kept: &KeptForms,
    refusals: &mut Refusals,
) -> Result<DrfLayout, TargetFailure> {
    let api_class = identifier_of(&PYTHON, &ir.api.name.segments, Role::Schema, None)?;
    let mut claims = NameClaims::new(NameCase::Sensitive, CodeLanguage::Python);
    let mut layout = DrfLayout {
        api_class,
        operations: IndexMap::new(),
        owners: IndexMap::new(),
        error_classes: IndexMap::new(),
        error_factories: IndexMap::new(),
        credentials: IndexMap::new(),
    };

    claims.claim(
        &format!("{}{CONTRACT_ERROR_SUFFIX}", layout.api_class),
        "the api's contract error",
        &IrLocation::root().below(&["api", "name"]),
        refusals,
    );

    name_errors(ir, &mut layout, &mut claims, refusals)?;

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

        if !layout.owners.contains_key(&owner) {
            let protocol = claimed_identifier(
                &mut claims,
                &owner,
                Role::Endpoints,
                &format!("the endpoints protocol of '{}'", owner.join("-")),
                &at.below(&["name"]),
                refusals,
            )?;
            let key = identifier_of(&PYTHON, &owner, Role::Member, None)?;

            layout
                .owners
                .insert(owner.clone(), HandlerOwner { protocol, key });
        }

        let handler_owner =
            layout.owners.get(&owner).cloned().ok_or_else(|| {
                seampact_diagnostics::InternalError::new("the owner was just added")
            })?;
        let names = operation_names(operation, handler_owner, &mut claims, &at, refusals)?;

        layout.operations.insert(operation.id.to_string(), names);
    }

    layout.credentials = identity_credentials(ir, kept, &mut claims, refusals)?;

    Ok(layout)
}

// One exception and one factory name per error code, in code order.
fn name_errors(
    ir: &ContractIr,
    layout: &mut DrfLayout,
    claims: &mut NameClaims,
    refusals: &mut Refusals,
) -> Result<(), TargetFailure> {
    let mut codes: Vec<&ErrorCode> = ir.errors.keys().collect();

    codes.sort_by(|left, right| left.as_str().cmp(right.as_str()));

    for code in codes {
        let at = IrLocation::error_location(code.as_str());
        let segments = split_wire_name(code.as_str())?;

        if segments.is_empty() {
            refusals.inconsistent(
                "error.code.no-segment",
                &format!("The error code '{code}' has no name segment"),
                &at,
            );

            continue;
        }

        let class_name = claimed_identifier(
            claims,
            &segments,
            Role::Error,
            &format!("the exception of error '{code}'"),
            &at,
            refusals,
        )?;

        layout.error_classes.insert(code.to_string(), class_name);
        layout.error_factories.insert(
            code.to_string(),
            identifier_of(&PYTHON, &segments, Role::Member, None)?,
        );
    }

    Ok(())
}

fn operation_names(
    operation: &Operation,
    owner: HandlerOwner,
    claims: &mut NameClaims,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<OperationNames, TargetFailure> {
    let segments = &operation.name.segments;
    let claimant = format!("a type of operation '{}'", operation.id);
    let name_at = at.below(&["name"]);
    let mut type_name = |role: Role, words: &[&str], status: Option<i64>| {
        let mut written = segments.clone();

        written.extend(words.iter().map(|word| (*word).to_owned()));

        let class_name = identifier_of(&PYTHON, &written, role, status)?;

        claims.claim(&class_name, &claimant, &name_at, refusals);

        Ok::<String, TargetFailure>(class_name)
    };
    let request = type_name(Role::Schema, &[REQUEST_SEGMENT], None)?;
    let input = type_name(Role::Input, &[], None)?;
    let path = if operation.params.path.is_empty() {
        None
    } else {
        Some(type_name(Role::Path, &[], None)?)
    };
    let query = if operation.params.query.is_empty() {
        None
    } else {
        Some(type_name(Role::Query, &[], None)?)
    };
    let headers = if handler_headers(operation).is_empty() {
        None
    } else {
        Some(type_name(Role::Headers, &[], None)?)
    };
    let scopes = if operation.scopes.is_empty() {
        None
    } else {
        Some(type_name(Role::Schema, &[SCOPES_SEGMENT], None)?)
    };
    let result = type_name(Role::Schema, &[RESULT_SEGMENT], None)?;
    let errors = type_name(Role::Errors, &[], None)?;
    let page = if operation.paging.is_some() {
        Some(type_name(Role::Schema, &[PAGE_SEGMENT], None)?)
    } else {
        None
    };
    let mut responses = IndexMap::new();

    for response in &operation.responses {
        responses.insert(
            response.status,
            type_name(Role::Response, &[], Some(response.status))?,
        );
    }

    Ok(OperationNames {
        request,
        input,
        path,
        query,
        headers,
        scopes,
        result,
        errors,
        page,
        method: identifier_of(&PYTHON, segments, Role::Operation, None)?,
        owner,
        responses,
    })
}

// The identifier of `segments` in `role`, claimed for `claimant`.
fn claimed_identifier(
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
