//! The rights and rules the operations ask, through their requires and their field rights, and the codes
//! that deny a caller; one walk for every reader.

use std::hash::Hash;

use indexmap::{IndexMap, IndexSet};
use seampact_ir::{ContractIr, ErrorRole, Operation, Requirement};
use seampact_target::IrLocation;

use crate::contract_facts::identity_of;

/// Which declaration table an asked requirement is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RequirementMember {
    /// The api's `rights`.
    Rights,
    /// The api's `rules`.
    Rules,
}

impl RequirementMember {
    /// The member as the IR writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rights => "rights",
            Self::Rules => "rules",
        }
    }
}

/// A right or rule an operation asks.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AskedRequirement {
    /// Where its declaration is.
    pub member: RequirementMember,
    /// Its id.
    pub name: String,
}

/// The requirements `operation` asks, those of its `requires` first, then its field rights'.
#[must_use]
pub fn asked_requirements(operation: &Operation) -> Vec<AskedRequirement> {
    let from_requires = operation
        .requires
        .iter()
        .filter_map(|requirement| match requirement {
            Requirement::Right(right) => Some(AskedRequirement {
                member: RequirementMember::Rights,
                name: right.right.as_str().to_owned(),
            }),
            Requirement::Rule(rule) => Some(AskedRequirement {
                member: RequirementMember::Rules,
                name: rule.rule.as_str().to_owned(),
            }),
            Requirement::Unknown(_) => None,
        });

    let from_field_rights = operation
        .field_rights
        .iter()
        .map(|field_right| AskedRequirement {
            member: RequirementMember::Rights,
            name: field_right.right.as_str().to_owned(),
        });

    from_requires.chain(from_field_rights).collect()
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
    /// Whether it is a right or a rule.
    pub member: RequirementMember,
    /// The right's or rule's id.
    pub name: String,
    /// The denial codes its declaration lists.
    pub codes: Vec<String>,
    /// The operations that ask it, one entry per ask.
    pub operations: Vec<&'ir Operation>,
    /// Its params schema, when its declaration has one.
    pub params: Option<RequirementParams>,
}

/// Each name of a right or rule an operation of `ir` asks, in the order first asked.
///
/// A right and a rule of one name are one entry, for a server whose app decides both under that name.
#[must_use]
pub fn requirement_names(ir: &ContractIr) -> Vec<RequirementName<'_>> {
    grouped_requirements(ir, |asked| asked.name.clone())
}

/// Each right and each rule an operation of `ir` asks, in the order first asked.
///
/// A right and a rule of one name are two entries.
#[must_use]
pub fn requirement_declarations(ir: &ContractIr) -> Vec<RequirementName<'_>> {
    grouped_requirements(ir, Clone::clone)
}

fn grouped_requirements<Key: Eq + Hash>(
    ir: &ContractIr,
    key_of: impl Fn(&AskedRequirement) -> Key,
) -> Vec<RequirementName<'_>> {
    let mut by_key: IndexMap<Key, RequirementName<'_>> = IndexMap::new();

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
            let entry = by_key
                .entry(key_of(&asked))
                .or_insert_with(|| RequirementName {
                    member: asked.member,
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

    by_key.into_values().collect()
}

/// The default code of the role `unauthenticated` (ADR 0006), which every registry declares.
const DEFAULT_UNAUTHENTICATED_CODE: &str = "api.unauthenticated";

/// The denial codes the operations of `identity_id` declare for a missing or refused credential.
#[must_use]
pub fn unauthenticated_codes(ir: &ContractIr, identity_id: &str) -> Vec<String> {
    let operations = ir
        .operations
        .iter()
        .filter(|operation| identity_of(operation).is_some_and(|id| id.as_str() == identity_id));

    bound_unauthenticated_codes(operations)
}

/// The codes of the api's error for a refused credential, whichever identity asks it: those its
/// operations bind to the role `unauthenticated`, else the role's default code.
#[must_use]
pub fn api_unauthenticated_codes(ir: &ContractIr) -> Vec<String> {
    let codes = bound_unauthenticated_codes(&ir.operations);

    if codes.is_empty() {
        return vec![DEFAULT_UNAUTHENTICATED_CODE.to_owned()];
    }

    codes
}

fn bound_unauthenticated_codes<'operation>(
    operations: impl IntoIterator<Item = &'operation Operation>,
) -> Vec<String> {
    let codes: IndexSet<&str> = operations
        .into_iter()
        .flat_map(|operation| &operation.errors)
        .filter(|error| {
            error.roles.as_ref().is_some_and(|roles| {
                roles
                    .iter()
                    .any(|binding| matches!(binding.role, ErrorRole::Unauthenticated))
            })
        })
        .map(|error| error.code.as_str())
        .collect();

    codes.into_iter().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use seampact_target_testing::{TestResult, reference_ir as ir_of, reference_ir_with};
    use serde_json::json;

    use super::*;

    fn ir() -> TestResult<ContractIr> {
        ir_of("tasks")
    }

    #[test]
    fn the_unauthenticated_codes_of_an_identity_are_listed_once() -> TestResult {
        let ir = ir()?;

        assert_eq!(unauthenticated_codes(&ir, "user"), ["api.unauthenticated"]);
        assert_eq!(
            unauthenticated_codes(&ir, "nobody"),
            [] as [std::string::String; 0]
        );

        Ok(())
    }

    #[test]
    fn lists_each_right_and_rule_once_in_the_order_first_asked() -> TestResult {
        let ir = ir()?;

        let names = requirement_names(&ir);
        let listed: Vec<&str> = names.iter().map(|entry| entry.name.as_str()).collect();

        assert_eq!(
            listed,
            [
                "tasks.seeEffort",
                "roles",
                "throttle",
                "recentAuth",
                "tasks.read",
                "preferences.digest",
                "tasks.update"
            ]
        );
        let roles = names
            .iter()
            .find(|entry| entry.name == "roles")
            .ok_or("no roles")?;

        assert_eq!(roles.codes, ["api.forbidden"]);
        assert_eq!(
            roles.params.as_ref().map(|params| params.schema.as_str()),
            Some("RolesParams")
        );
        assert_eq!(
            roles
                .params
                .as_ref()
                .map(|params| params.location.member.as_str()),
            Some("/rights/roles/params")
        );
        assert!(
            roles
                .operations
                .iter()
                .all(|operation| operation.requires.len() + operation.field_rights.len() > 0)
        );

        Ok(())
    }

    #[test]
    fn a_right_and_a_rule_of_one_name_are_two_declarations() -> TestResult {
        let ir = reference_ir_with("tasks", |document| {
            let rule = document["rules"]["throttle"].clone();

            document["rules"]["roles"] = rule;

            for operation in document["operations"]
                .as_array_mut()
                .ok_or("no operations")?
            {
                if operation["id"] == "assignTask" {
                    operation["requires"]
                        .as_array_mut()
                        .ok_or("no requires")?
                        .push(json!({ "kind": "rule", "rule": "roles" }));
                }
            }

            Ok(())
        })?;
        let members_of_roles = |entries: Vec<RequirementName<'_>>| -> Vec<RequirementMember> {
            entries
                .iter()
                .filter(|entry| entry.name == "roles")
                .map(|entry| entry.member)
                .collect()
        };

        assert_eq!(
            members_of_roles(requirement_names(&ir)),
            [RequirementMember::Rights]
        );
        assert_eq!(
            members_of_roles(requirement_declarations(&ir)),
            [RequirementMember::Rights, RequirementMember::Rules]
        );

        Ok(())
    }
}
