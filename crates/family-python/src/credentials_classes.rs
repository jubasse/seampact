//! The credentials class of each security identity, shared by the Python targets: its name, its
//! attribute per scheme the kept operations read, and the frozen class itself, one `str | None`
//! per scheme, hidden from `repr`.

use indexmap::IndexMap;
use seampact_code_model::{
    Attribute, Declaration, DeclarationKind, Expression, Field, Member, Method, Statement, TypeUse,
    identifier_of, identity_of,
};
use seampact_diagnostics::InternalError;
use seampact_ir::ContractIr;
use seampact_naming::{NameSource, Role, SegmentsOptions, SegmentsResult, segments_of};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use crate::name_claims::NameClaims;
use crate::python_names::member_identifier;

const REDACTED: &str = "[redacted]";
const CREDENTIALS_SEGMENT: &str = "credentials";
const COLLISION_CODE: &str = "name.collision";

/// The credentials class of one identity and its attribute per scheme, in scheme order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialsNames {
    /// The class.
    pub class_name: String,
    /// The attribute of each scheme, by scheme id.
    pub attributes: IndexMap<String, String>,
}

/// Per identity the kept operations read, its credentials class and the schemes those operations
/// read it through; the class names are claimed in `claims`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn identity_credentials(
    ir: &ContractIr,
    kept_operations: &[&str],
    claims: &mut NameClaims,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, CredentialsNames>, TargetFailure> {
    let mut schemes_by_identity: IndexMap<String, IndexMap<String, IrLocation>> = IndexMap::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let Some(identity) = identity_of(operation) else {
            continue;
        };

        if !kept_operations.contains(&operation.id.as_str()) {
            continue;
        }

        let at = IrLocation::operation_location(index, operation.id.clone())
            .below(&["access", "schemes"]);
        let schemes = schemes_by_identity.entry(identity.to_string()).or_default();

        for scheme in scheme_ids_of(operation) {
            schemes.entry(scheme).or_insert_with(|| at.clone());
        }
    }

    schemes_by_identity.sort_keys();

    let mut credentials: IndexMap<String, CredentialsNames> = IndexMap::new();

    for (identity, schemes) in &schemes_by_identity {
        let mut segments = split_name(identity)?;

        if segments.is_empty() {
            segments = vec![identity.clone()];
        }

        segments.push(CREDENTIALS_SEGMENT.to_owned());

        let class_name = claims.claim(
            identifier_of(&seampact_code_model::PYTHON, &segments, Role::Schema, None)?,
            &format!("the credentials of identity '{identity}'"),
            &IrLocation::root().below(&["identities", identity]),
            refusals,
        );
        let attributes = scheme_attributes(identity, schemes, refusals)?;

        credentials.insert(
            identity.clone(),
            CredentialsNames {
                class_name,
                attributes,
            },
        );
    }

    Ok(credentials)
}

/// The frozen class of `identity`'s credentials, under `decorator`; the class holds nothing when
/// no scheme reads the identity.
#[must_use]
pub fn credentials_class(
    decorator: Attribute,
    identity: &str,
    names: &CredentialsNames,
) -> Declaration {
    let attributes: Vec<&String> = names.attributes.values().collect();
    let mut members: Vec<Member> = Vec::new();

    for attribute in &attributes {
        members.push(Member::Field(Field {
            name: (*attribute).clone(),
            doc: Vec::new(),
            attributes: Vec::new(),
            visibility: None,
            modifiers: Vec::new(),
            type_use: Some(TypeUse::named("str").nullable()),
            default: Some(Expression::Null),
        }));
    }

    if !attributes.is_empty() {
        let rendered: Vec<String> = attributes
            .iter()
            .map(|attribute| format!("{attribute}={REDACTED}"))
            .collect();
        let shown = format!("{}({})", names.class_name, rendered.join(", "));

        members.push(Member::Method(Method {
            name: "__repr__".to_owned(),
            doc: Vec::new(),
            attributes: Vec::new(),
            visibility: None,
            modifiers: Vec::new(),
            parameters: Vec::new(),
            returns: Some(TypeUse::named("str")),
            body: Some(vec![Statement::Return(Some(Expression::StringLiteral(
                shown,
            )))]),
        }));
    }

    Declaration {
        kind: DeclarationKind::Class,
        name: names.class_name.clone(),
        doc: vec![format!(
            "The credentials a request presents for identity '{identity}', one per scheme, None when absent."
        )],
        attributes: vec![decorator],
        visibility: None,
        modifiers: Vec::new(),
        extends: Vec::new(),
        implements: Vec::new(),
        members,
    }
}

fn scheme_ids_of(operation: &seampact_ir::Operation) -> Vec<String> {
    match &operation.access {
        seampact_ir::Access::Identity(access) => {
            access.schemes.iter().map(ToString::to_string).collect()
        }
        seampact_ir::Access::Optional(access) => {
            access.schemes.iter().map(ToString::to_string).collect()
        }
        _ => Vec::new(),
    }
}

fn split_name(written: &str) -> Result<Vec<String>, TargetFailure> {
    let split = segments_of(written, NameSource::Name, &SegmentsOptions::default())
        .map_err(|error| InternalError::new(error.to_string()))?;

    match split {
        SegmentsResult::Segments(segments) => Ok(segments),
        SegmentsResult::NoSegment => Ok(Vec::new()),
    }
}

fn scheme_attributes(
    identity: &str,
    schemes: &IndexMap<String, IrLocation>,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut sorted: Vec<(&String, &IrLocation)> = schemes.iter().collect();
    let mut attributes: IndexMap<String, String> = IndexMap::new();

    sorted.sort_by_key(|(scheme, _)| scheme.as_str());

    for (scheme, at) in sorted {
        let Some(attribute) = member_identifier(scheme, None)? else {
            refusals.inconsistent(
                "scheme.no-segment",
                &format!("The scheme '{scheme}' yields no name segment"),
                at,
            );

            continue;
        };

        if attributes.values().any(|known| *known == attribute) {
            refusals.add(
                COLLISION_CODE,
                format!(
                    "The credentials of identity '{identity}' would hold two schemes as '{attribute}'."
                ),
                "Rename one of the schemes in the contract.",
                at,
            );

            continue;
        }

        attributes.insert(scheme.clone(), attribute);
    }

    Ok(attributes)
}
