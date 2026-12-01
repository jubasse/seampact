//! The route table entries of an operation's scopes and identities: where each scope id is read,
//! how a credential is read, and which principal an identity authenticates.

use seampact_ir::{ContractIr, Principal, RightSubject, Scheme, ValueSource, ValueSourceIn};
use seampact_target::{
    ExportRef, IrLocation, NotGeneratedForm, Refusal, ValidatorsDescriptor, refuse_inconsistent_ir,
    refuse_not_generated_yet, refuse_unknown_value_at,
};

use crate::module_imports::ModuleImports;
use crate::refusal_code;
use crate::route_table_source::{SourceExpression, SourceValue};

const VALUE_SOURCES: [ValueSourceIn; 4] = [
    ValueSourceIn::Path,
    ValueSourceIn::Scope,
    ValueSourceIn::Principal,
    ValueSourceIn::HolderField,
];

/// The validators link's descriptor and the module's imports of its validators.
#[derive(Debug)]
pub struct ValidatorLink<'link> {
    /// What the validators target wrote.
    pub validators: &'link ValidatorsDescriptor,
    /// The module's imports of those validators.
    pub imports: ModuleImports<'link>,
}

/// The principal an identity authenticates, as the route table holds it: its schema and the
/// expression of its output validator, both absent when it is refused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrincipalEntry {
    /// The principal schema's id.
    pub principal_schema: Option<String>,
    /// The principal's output validator.
    pub principal_validator: Option<SourceExpression>,
}

/// The subject a right's check reads: the resource type, the scope, or the right's own id.
#[must_use]
pub fn subject_type(ir: &ContractIr, right_id: &str) -> String {
    match ir.rights.get(right_id).map(|right| &right.subject) {
        Some(RightSubject::Resource(resource)) => resource.r#type.segments.join("-"),
        Some(RightSubject::Scope(scope)) => scope.scope.as_str().to_owned(),
        _ => right_id.to_owned(),
    }
}

/// Where a value is read from; a source the runtime does not read is pushed on `refusals`.
pub fn value_source(
    source: &ValueSource,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    if !VALUE_SOURCES.contains(&source.r#in) || source.name.is_none() {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ValueSource,
            &format!("A value read from '{}'", source.r#in.as_str()),
            location,
        ));
    }

    source_entry(source)
}

fn source_entry(source: &ValueSource) -> SourceValue {
    SourceValue::object([
        ("in", SourceValue::text(source.r#in.as_str())),
        ("name", SourceValue::optional_text(source.name.as_deref())),
    ])
}

/// Where a scope id is read from; any source but the path is pushed on `refusals`.
pub fn scope_source(
    source: &ValueSource,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    if source.r#in != ValueSourceIn::Path {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ScopeSource,
            &format!("A scope id read from '{}'", source.r#in.as_str()),
            location,
        ));

        return source_entry(source);
    }

    value_source(source, location, refusals)
}

/// How the credential of scheme `scheme_id` is read; a scheme that is not declared, not known or
/// not read by the runtime is pushed on `refusals`, and the entry is `null`.
pub fn credential_source(
    ir: &ContractIr,
    scheme_id: &str,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let (form, kind) = match ir.schemes.get(scheme_id) {
        None | Some(Scheme::Unknown(_)) => {
            refusals.push(refuse_inconsistent_ir(
                refusal_code::SCHEME_UNRESOLVED,
                &format!("The scheme '{scheme_id}' is not declared or not known"),
                location,
            ));

            return SourceValue::Null;
        }
        Some(Scheme::Bearer(_)) => return credential_entry(scheme_id, "bearer", None),
        Some(Scheme::Cookie(scheme)) => {
            return credential_entry(scheme_id, "cookie", Some(&scheme.name));
        }
        Some(Scheme::Header(scheme)) => {
            return credential_entry(scheme_id, "header", Some(&scheme.name.to_lowercase()));
        }
        Some(Scheme::Query(_)) => (NotGeneratedForm::SchemeQuery, "query"),
        Some(Scheme::Basic(_)) => (NotGeneratedForm::SchemeBasic, "basic"),
        Some(Scheme::Signature(_)) => (NotGeneratedForm::SchemeSignature, "signature"),
    };

    refusals.push(refuse_not_generated_yet(
        form,
        &format!("A '{kind}' credential scheme"),
        location,
    ));

    SourceValue::Null
}

fn credential_entry(scheme_id: &str, kind: &str, name: Option<&str>) -> SourceValue {
    SourceValue::object([
        ("scheme", SourceValue::text(scheme_id)),
        ("in", SourceValue::text(kind)),
        ("name", SourceValue::optional_text(name)),
    ])
}

/// The principal entry of an identity; a principal the runtime cannot check is pushed on
/// `refusals`, and the entry is empty.
pub fn principal_entry(
    principal: &Principal,
    link: &mut ValidatorLink<'_>,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> PrincipalEntry {
    let schema = match principal {
        Principal::Unknown(unknown) => {
            refusals.push(refuse_unknown_value_at(
                &location.below(&["principal", "kind"]),
                unknown.tag(),
            ));

            return PrincipalEntry::default();
        }
        Principal::Variants(_) => {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::PrincipalVariants,
                "A principal with variants",
                location,
            ));

            return PrincipalEntry::default();
        }
        Principal::Schema(principal) => principal.schema.as_str(),
    };

    let validator_ref: Option<&ExportRef> = link
        .validators
        .schemas
        .get(schema)
        .and_then(|exports| exports.output.as_ref());

    let Some(validator_ref) = validator_ref else {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::LINK_VALIDATORS_PRINCIPAL_MISSING,
            &format!(
                "The validators link has no output validator for the principal schema '{schema}'"
            ),
            location,
        ));

        return PrincipalEntry::default();
    };

    PrincipalEntry {
        principal_schema: Some(schema.to_owned()),
        principal_validator: Some(
            link.imports
                .expression(&validator_ref.module, &validator_ref.export),
        ),
    }
}
