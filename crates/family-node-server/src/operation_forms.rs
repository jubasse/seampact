//! The forms of an operation and of the access declarations it asks that the route table refuses
//! by name.

use std::collections::HashSet;

use seampact_ir::{ContractIr, Operation};
use seampact_target::{IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet};

use crate::asked_requirements::{RequirementMember, asked_requirements};

const SCOPES_MEMBER: &str = "scopes";

/// What an operation can carry that the runtime does not serve yet; each one present is pushed on
/// `refusals` at its member of the operation at `location`.
pub fn refuse_operation_forms(
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    let has_restricted_sort_key = operation
        .paging
        .as_ref()
        .is_some_and(|paging| paging.sort_keys.iter().any(|key| key.right.is_some()));
    let absent_forms = [
        (
            NotGeneratedForm::PrincipalRequires,
            "A principal requirement",
            !operation.principal_requires.is_empty(),
            "principalRequires",
        ),
        (
            NotGeneratedForm::Bindings,
            "A principal binding",
            !operation.bindings.is_empty(),
            "bindings",
        ),
        (
            NotGeneratedForm::Upstream,
            "An upstream service call",
            !operation.upstream.is_empty(),
            "upstream",
        ),
        (
            NotGeneratedForm::Degradable,
            "A degradable operation",
            operation.degradable.is_some(),
            "degradable",
        ),
        (
            NotGeneratedForm::Features,
            "An operation feature",
            !operation.features.is_empty(),
            "features",
        ),
        (
            NotGeneratedForm::Extensions,
            "An operation extension value",
            !operation.extensions.is_empty(),
            "extensions",
        ),
        (
            NotGeneratedForm::PagingSortKeyRestricted,
            "A restricted sort key",
            has_restricted_sort_key,
            "paging",
        ),
    ];

    for (form, description, is_present, member) in absent_forms {
        if is_present {
            refusals.push(refuse_not_generated_yet(
                form,
                description,
                &location.below(&[member]),
            ));
        }
    }
}

/// The extension values of the rights, rules and scopes some operation asks, each refused by name.
#[must_use]
pub fn access_extension_refusals(ir: &ContractIr) -> Vec<Refusal> {
    let mut asked: HashSet<(&str, String)> = HashSet::new();

    for operation in &ir.operations {
        for requirement in asked_requirements(operation) {
            asked.insert((requirement.member.as_str(), requirement.name));
        }

        for scope in &operation.scopes {
            asked.insert((SCOPES_MEMBER, scope.scope.as_str().to_owned()));
        }
    }

    let rights = ir.rights.iter().map(|(name, right)| {
        (
            NotGeneratedForm::RightExtensions,
            "right",
            RequirementMember::Rights.as_str(),
            name.as_str(),
            !right.extensions.is_empty(),
        )
    });
    let rules = ir.rules.iter().map(|(name, rule)| {
        (
            NotGeneratedForm::RuleExtensions,
            "rule",
            RequirementMember::Rules.as_str(),
            name.as_str(),
            !rule.extensions.is_empty(),
        )
    });
    let scopes = ir.scopes.iter().map(|(name, scope)| {
        (
            NotGeneratedForm::ScopeExtensions,
            "scope",
            SCOPES_MEMBER,
            name.as_str(),
            !scope.extensions.is_empty(),
        )
    });

    rights
        .chain(rules)
        .chain(scopes)
        .filter(|(_, _, member, name, has_extensions)| {
            *has_extensions && asked.contains(&(*member, (*name).to_owned()))
        })
        .map(|(form, kind, member, name, _)| {
            refuse_not_generated_yet(
                form,
                &format!("An extension value of the {kind} '{name}'"),
                &IrLocation::root().below(&[member, name, "extensions"]),
            )
        })
        .collect()
}
