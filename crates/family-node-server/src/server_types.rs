//! The framework-neutral types of a Node server boundary, typed from the types link: the
//! handler interface of each resource (ADR 0007 `handlers: perResource`) and the hook types the
//! app registers.

use indexmap::{IndexMap, IndexSet};
use seampact_family_typescript::{
    internal_naming_error, string_literal, type_script_identifier, union_or_never,
};
use seampact_ir::{Access, ContractIr, Identity, Operation, Principal};
use seampact_naming::{Role, derive_name};
use seampact_target::{
    IrLocation, Refusal, TargetFailure, TypesDescriptor, refuse_inconsistent_ir,
};

use crate::asked_requirements::{RequirementMember, asked_requirements};
use crate::refusal_code;
use crate::type_imports::TypeImports;

/// The module name of an api's handler interfaces.
pub const HANDLERS_MODULE: &str = "handlers";

/// The package that exports the hook types of a boundary.
pub(crate) const HOOKS_PACKAGE: &str = "@seampact/hooks";
/// The export of the type of what each handler reads of its caller.
pub(crate) const OPERATION_ACCESS_EXPORT: &str = "OperationAccess";
/// The export of the type of what each handler receives.
pub(crate) const HANDLER_INPUTS_EXPORT: &str = "HandlerInputs";

const RESOLVED_SCOPE_TYPE: &str = "ResolvedScope";
const EMPTY_ACCESS_TYPE: &str = "Record<never, never>";
const UNAUTHENTICATED_ROLE: &str = "unauthenticated";
const UNKNOWN_TYPE: &str = "unknown";

/// The name of an operation's method, decorator and handler member (ADR 0007 `operation` role).
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the naming rules cannot derive.
pub fn operation_identifier(operation: &Operation) -> Result<String, TargetFailure> {
    let derived = derive_name(&operation.name.segments, Role::Operation, None)
        .map_err(|error| internal_naming_error(&error))?;

    type_script_identifier(&derived)
}

/// The name of the handler interface of the resource `operation` belongs to, else of its surface.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the naming rules cannot derive.
pub fn handler_interface_name(
    ir: &ContractIr,
    operation: &Operation,
) -> Result<String, TargetFailure> {
    let owner = operation.resource.as_ref().map_or_else(
        || {
            ir.api.surfaces.get(operation.surface.as_str()).map_or_else(
                || operation.surface.as_str().to_owned(),
                |surface| surface.name.segments.join(" "),
            )
        },
        |resource| resource.r#type.clone(),
    );
    let mut words = ascii_words(&owner.to_lowercase());

    if words.is_empty() {
        words = vec![operation.surface.as_str().to_owned()];
    }

    let derived = derive_name(&words, Role::Endpoints, None)
        .map_err(|error| internal_naming_error(&error))?;

    type_script_identifier(&derived)
}

// `text.match(/[a-z0-9]+/g)`: the runs of lower case ASCII letters and digits.
fn ascii_words(text: &str) -> Vec<String> {
    text.split(|character: char| !(character.is_ascii_lowercase() || character.is_ascii_digit()))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// An import of the names the body uses, so a strict consumer's `noUnusedLocals` finds none unused.
#[must_use]
pub fn import_line(names: &[&str], from: &str, body: &str) -> String {
    let used: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| uses_word(body, name))
        .collect();

    format!(
        "import type {{ {} }} from {};",
        used.join(", "),
        seampact_family_typescript::module_specifier_literal(from)
    )
}

// `new RegExp("\\b" + name + "\\b").test(body)` for a name of word characters.
fn uses_word(body: &str, name: &str) -> bool {
    let is_word_character = |character: char| character.is_ascii_alphanumeric() || character == '_';

    body.match_indices(name).any(|(start, _)| {
        let before = body.get(..start).and_then(|text| text.chars().next_back());
        let after = body
            .get(start + name.len()..)
            .and_then(|text| text.chars().next());

        !before.is_some_and(is_word_character) && !after.is_some_and(is_word_character)
    })
}

/// The denial codes the operations of `identity_id` declare for a missing or refused credential.
#[must_use]
pub fn unauthenticated_codes(ir: &ContractIr, identity_id: &str) -> Vec<String> {
    let codes: IndexSet<&str> = ir
        .operations
        .iter()
        .filter(|operation| access_identity(&operation.access).is_some_and(|id| id == identity_id))
        .flat_map(|operation| &operation.errors)
        .filter(|error| {
            error.roles.as_ref().is_some_and(|roles| {
                roles
                    .iter()
                    .any(|binding| binding.role.as_str() == UNAUTHENTICATED_ROLE)
            })
        })
        .map(|error| error.code.as_str())
        .collect();

    codes.into_iter().map(str::to_owned).collect()
}

/// The identity an access reads, when it has one.
pub(crate) fn access_identity(access: &Access) -> Option<&str> {
    match access {
        Access::Identity(identity) => Some(identity.identity.as_str()),
        Access::Optional(optional) => Some(optional.identity.as_str()),
        Access::Public(_) | Access::Unknown(_) => None,
    }
}

/// The type of the principal `identity_id` authenticates, or `unknown` when the identity names none.
pub fn principal_type(
    ir: &ContractIr,
    identity_id: &str,
    descriptor: &TypesDescriptor,
    imports: &mut TypeImports<'_>,
    refusals: &mut Vec<Refusal>,
) -> String {
    let principal = match ir.identities.get(identity_id) {
        Some(Identity::Credential(identity)) => Some(&identity.principal),
        Some(Identity::Signed(identity)) => Some(&identity.principal),
        _ => None,
    };

    let Some(Principal::Schema(principal)) = principal else {
        return UNKNOWN_TYPE.to_owned();
    };

    let schema = principal.schema.as_str();
    let reference = descriptor
        .schemas
        .get(schema)
        .and_then(|exports| exports.output.as_ref());

    let Some(reference) = reference else {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::LINK_TYPES_SCHEMA_MISSING,
            &format!("The types link has no output type for the principal '{schema}'"),
            &IrLocation::root().below(&["identities", identity_id]),
        ));

        return UNKNOWN_TYPE.to_owned();
    };

    imports.reference(reference)
}

/// The type of what the handler of `operation` receives of its access: the principal and the scopes.
pub fn handler_access_type(
    ir: &ContractIr,
    operation: &Operation,
    descriptor: &TypesDescriptor,
    imports: &mut TypeImports<'_>,
) -> String {
    // The hooks module reports a missing principal type; it names the same identities.
    let mut reported_by_hooks_module: Vec<Refusal> = Vec::new();
    let principal = match &operation.access {
        Access::Identity(access) => Some((access.identity.as_str(), false)),
        Access::Optional(access) => Some((access.identity.as_str(), true)),
        Access::Public(_) | Access::Unknown(_) => None,
    }
    .map(|(identity, is_optional)| {
        let principal = principal_type(
            ir,
            identity,
            descriptor,
            imports,
            &mut reported_by_hooks_module,
        );

        if is_optional {
            format!("{principal} | null")
        } else {
            principal
        }
    });
    let scopes: Vec<String> = operation
        .scopes
        .iter()
        .map(|scope| {
            format!(
                "readonly {}: {RESOLVED_SCOPE_TYPE}",
                string_literal(scope.scope.as_str())
            )
        })
        .collect();
    let mut members: Vec<String> = Vec::new();

    if let Some(principal) = principal {
        members.push(format!("readonly principal: {principal}"));
    }

    if !scopes.is_empty() {
        members.push(format!("readonly scopes: {{ {} }}", scopes.join("; ")));
    }

    if members.is_empty() {
        return EMPTY_ACCESS_TYPE.to_owned();
    }

    format!("{{ {} }}", members.join("; "))
}

/// The params schema of a right or rule, and where it is declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementParams {
    /// The params schema's id.
    pub schema: String,
    /// The declaration's `params` member.
    pub location: IrLocation,
}

/// A right or rule some operation asks, with its denial codes, the operations that ask it and
/// its params schema.
#[derive(Debug, Clone)]
pub struct RequirementName<'ir> {
    /// The right's or rule's id.
    pub name: String,
    /// The denial codes its declaration lists.
    pub codes: Vec<String>,
    /// The operations that ask it, one entry per ask.
    pub operations: Vec<&'ir Operation>,
    /// Its params schema, when its declaration has one.
    pub params: Option<RequirementParams>,
}

/// Each right and rule an operation of `ir` asks, in the order first asked.
#[must_use]
pub fn requirement_names(ir: &ContractIr) -> Vec<RequirementName<'_>> {
    let mut by_name: IndexMap<String, RequirementName<'_>> = IndexMap::new();

    for operation in &ir.operations {
        for asked in asked_requirements(operation) {
            let (errors, params) = match asked.member {
                RequirementMember::Rights => ir
                    .rights
                    .get(asked.name.as_str())
                    .map(|right| (&right.errors, right.params.as_ref())),
                RequirementMember::Rules => ir
                    .rules
                    .get(asked.name.as_str())
                    .map(|rule| (&rule.errors, rule.params.as_ref())),
            }
            .unzip();
            let params = params.flatten().map(|schema| RequirementParams {
                schema: schema.as_str().to_owned(),
                location: IrLocation::root().below(&[asked.member.as_str(), &asked.name, "params"]),
            });
            let entry = by_name
                .entry(asked.name.clone())
                .or_insert_with(|| RequirementName {
                    name: asked.name.clone(),
                    codes: errors
                        .into_iter()
                        .flatten()
                        .map(|code| code.as_str().to_owned())
                        .collect(),
                    operations: Vec::new(),
                    params,
                });

            entry.operations.push(operation);
        }
    }

    by_name.into_values().collect()
}

/// The denial type of a list of codes: each code with its params as an operation's errors type
/// declares them, or the union of what the code carries when no operation declares it.
pub fn denial_types<'run>(
    ir: &'run ContractIr,
    descriptor: &'run TypesDescriptor,
    imports: &'run mut TypeImports<'_>,
) -> impl FnMut(&[String]) -> String + 'run {
    move |codes| denial_type(ir, descriptor, imports, codes)
}

/// The denial type of `codes`, as [`denial_types`] writes it, for a caller that uses the imports
/// between two calls.
pub fn denial_type(
    ir: &ContractIr,
    descriptor: &TypesDescriptor,
    imports: &mut TypeImports<'_>,
    codes: &[String],
) -> String {
    let types: Vec<String> = codes
        .iter()
        .map(|code| {
            let errors = ir
                .operations
                .iter()
                .find(|candidate| {
                    candidate
                        .errors
                        .iter()
                        .any(|error| error.code.as_str() == code)
                })
                .and_then(|operation| descriptor.operations.get(operation.id.as_str()))
                .map(|exports| &exports.errors);
            let code_literal = string_literal(code);

            match errors {
                None => {
                    format!("{{ readonly code: {code_literal}; readonly params?: unknown }}")
                }
                Some(errors) => format!(
                    "Omit<Extract<{}, {{ code: {code_literal} }}>, \"status\">",
                    imports.reference(errors)
                ),
            }
        })
        .collect();

    union_or_never(&types)
}
