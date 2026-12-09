//! The facts of a contract IR that are not a declaration shape, read once for every family.
//!
//! A family builds its own tree over the code model; what the contract says about enum cases,
//! type names, identities and endpoints comes from here, never from a private copy.

use std::collections::HashMap;
use std::str::FromStr;

use seampact_ir::{
    Access, ContractIr, Enum, Identity, IdentityId, Name as IrName, Operation, Principal, SchemaId,
    SchemeId,
};
use seampact_naming::{NameSource, Role, SegmentsOptions, SegmentsResult, segments_of};
use seampact_plan::server_forms::{KeptForms, Refusals};
use seampact_target::{CodeLanguage, IrLocation, TargetFailure};

use crate::identifier_names::{checked_identifier_of, split_wire_name};
use crate::language_rules::LanguageRules;

/// How a language compares the names it claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameCase {
    /// Two names differing only by case are two names.
    Sensitive,
    /// Two names differing only by case take the same file or class.
    Insensitive,
}

/// The names one api claims, each with what claimed it, so a name taken twice is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameClaims {
    case: NameCase,
    language: &'static str,
    // Each claimed name as `case` compares it, and what claimed it.
    claimed: HashMap<String, String>,
}

impl NameClaims {
    /// An empty set of claims for `language`, comparing names by `case`.
    #[must_use]
    pub fn new(case: NameCase, language: CodeLanguage) -> Self {
        Self {
            case,
            language: language.display_name(),
            claimed: HashMap::new(),
        }
    }

    /// Claims `class_name` for `owner`, such as "the `FormRequest` of operation 'getTask'"; a name
    /// already claimed is refused as `name.collision` at `at`, and the first claim stays.
    pub fn claim(
        &mut self,
        class_name: &str,
        owner: &str,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) {
        let key = match self.case {
            NameCase::Sensitive => class_name.to_owned(),
            NameCase::Insensitive => class_name.to_ascii_lowercase(),
        };

        match self.claimed.get(&key) {
            None => {
                self.claimed.insert(key, owner.to_owned());
            }
            Some(previous) => refusals.add(
                "name.collision",
                format!(
                    "The {} class '{class_name}' would be written for both {previous} and {owner}.",
                    self.language
                ),
                "Rename one of them in the contract (a schema name, an operation's `operationId` or a property's `codeName`).",
                at,
            ),
        }
    }
}

/// The identity an operation's access reads and whether the access is optional.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessIdentity<'ir> {
    /// The identity the access reads.
    pub identity: &'ir IdentityId,
    /// Whether a request may arrive without credentials.
    pub optional: bool,
}

/// The identity an operation's access reads, `None` for a public route.
#[must_use]
pub fn access_identity(operation: &Operation) -> Option<AccessIdentity<'_>> {
    match &operation.access {
        Access::Identity(access) => Some(AccessIdentity {
            identity: &access.identity,
            optional: false,
        }),
        Access::Optional(access) => Some(AccessIdentity {
            identity: &access.identity,
            optional: true,
        }),
        _ => None,
    }
}

/// The identity an operation's access reads, `None` for a public route.
#[must_use]
pub fn identity_of(operation: &Operation) -> Option<&IdentityId> {
    access_identity(operation).map(|access| access.identity)
}

/// Whether the identity is a signed one, read from a signed payload rather than credentials.
#[must_use]
pub fn is_signed(ir: &ContractIr, identity: &IdentityId) -> bool {
    matches!(
        ir.identities.get(identity.as_str()),
        Some(Identity::Signed(_))
    )
}

/// The schemes the kept operations read the identity through, sorted.
#[must_use]
pub fn schemes_of(ir: &ContractIr, kept: &KeptForms, identity: &IdentityId) -> Vec<SchemeId> {
    let mut schemes: Vec<SchemeId> = Vec::new();

    for kept_operation in &kept.operations {
        let Some(operation) = ir.operations.get(kept_operation.index) else {
            continue;
        };
        let known = match &operation.access {
            Access::Identity(access) => Some((&access.identity, &access.schemes)),
            Access::Optional(access) => Some((&access.identity, &access.schemes)),
            _ => None,
        };

        let Some((read, access_schemes)) = known else {
            continue;
        };

        if read != identity {
            continue;
        }

        for scheme in access_schemes {
            if !schemes.contains(scheme) {
                schemes.push(scheme.clone());
            }
        }
    }

    schemes.sort_by(|left, right| left.as_str().cmp(right.as_str()));

    schemes
}

/// The schema of the identity's principal, `None` for an unknown identity or one with a principal
/// per variant.
#[must_use]
pub fn principal_schema<'ir>(ir: &'ir ContractIr, identity: &IdentityId) -> Option<&'ir SchemaId> {
    let principal = match ir.identities.get(identity.as_str()) {
        Some(Identity::Credential(credential)) => &credential.principal,
        Some(Identity::Signed(signed)) => &signed.principal,
        _ => return None,
    };

    match principal {
        Principal::Schema(declared) => Some(&declared.schema),
        _ => None,
    }
}

/// The name segments of the interface an operation's endpoints belong to.
///
/// A resource's operations share one interface; one without a resource joins its surface's, as on
/// the Spring target.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn endpoints_owner(
    ir: &ContractIr,
    operation: &Operation,
) -> Result<Option<Vec<String>>, TargetFailure> {
    if let Some(resource) = &operation.resource {
        let segments = split_wire_name(&resource.r#type)?;

        if !segments.is_empty() {
            return Ok(Some(segments));
        }
    }

    if let Some(surface) = ir.api.surfaces.get(operation.surface.as_str()) {
        return Ok(Some(surface.name.segments.clone()));
    }

    let segments = split_wire_name(operation.surface.as_str())?;

    Ok((!segments.is_empty()).then_some(segments))
}

/// The name segments of the enum value at `position`: its declared code name, else the value
/// split into words; empty for a value with no word.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a value the naming rules cannot split.
pub fn enum_case_segments(
    enumeration: &Enum,
    value: &str,
    position: usize,
) -> Result<Vec<String>, TargetFailure> {
    if let Some(code_name) = enumeration
        .code_names
        .as_ref()
        .and_then(|code_names| code_names.get(value))
    {
        return Ok(code_name.segments.clone());
    }

    let options = SegmentsOptions {
        code_name: None,
        position: Some(position + 1),
    };
    let split = segments_of(value, NameSource::EnumValue, &options)
        .map_err(|error| seampact_diagnostics::InternalError::new(error.to_string()))?;

    Ok(match split {
        SegmentsResult::Segments(segments) => segments,
        SegmentsResult::NoSegment => Vec::new(),
    })
}

/// The identifier of a type's name, or a refusal when the name is not one ADR 0007 builds an
/// identifier from; the placeholder for the refused name is the caller's choice.
pub fn type_identifier(
    rules: &LanguageRules,
    name: &IrName,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Option<String> {
    let Ok(role) = Role::from_str(name.role.as_str()) else {
        refusals.unknown_value(&at.below(&["role"]), name.role.as_str());

        return None;
    };

    match checked_identifier_of(rules, &name.segments, role, name.status) {
        Ok(identifier) => identifier,
        Err(error) => {
            refusals.inconsistent(
                "name.invalid",
                &format!("The name is not one ADR 0007 builds an identifier from ({error})"),
                at,
            );

            None
        }
    }
}
