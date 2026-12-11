//! The params schema of each right and rule the kept operations ask (`KeptForms.rightParams` and
//! `ruleParams`): the decide request carries it typed, and the binding names its record.

use seampact_ir::{ContractIr, Requirement, SchemaId};
use seampact_plan::server_forms::KeptForms;

/// The params schemas by right and by rule, each name once, in the order the operations first ask
/// for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccessParams {
    /// The params schema of each asked right that declares one.
    pub rights: Vec<(String, SchemaId)>,
    /// The params schema of each asked rule that declares one.
    pub rules: Vec<(String, SchemaId)>,
}

impl AccessParams {
    /// The params of the rights and rules the operations `kept` asks.
    #[must_use]
    pub fn of(ir: &ContractIr, kept: &KeptForms) -> Self {
        let mut params = Self::default();

        for operation in kept
            .operations
            .iter()
            .filter_map(|kept_operation| ir.operations.get(kept_operation.index))
        {
            let asked_rights = operation
                .requires
                .iter()
                .filter_map(|requirement| match requirement {
                    Requirement::Right(right) => Some(right.right.as_str()),
                    Requirement::Rule(_) | Requirement::Unknown(_) => None,
                })
                .chain(
                    operation
                        .field_rights
                        .iter()
                        .map(|field_right| field_right.right.as_str()),
                );

            for right in asked_rights {
                let declared = ir
                    .rights
                    .get(right)
                    .and_then(|declared| declared.params.as_ref());

                add_once(&mut params.rights, right, declared);
            }

            for requirement in &operation.requires {
                let Requirement::Rule(rule) = requirement else {
                    continue;
                };
                let declared = ir
                    .rules
                    .get(rule.rule.as_str())
                    .and_then(|declared| declared.params.as_ref());

                add_once(&mut params.rules, rule.rule.as_str(), declared);
            }
        }

        params
    }
}

// A name declared twice keeps its first place; a name with no params schema is not listed.
fn add_once(entries: &mut Vec<(String, SchemaId)>, name: &str, schema: Option<&SchemaId>) {
    let Some(schema) = schema else {
        return;
    };

    if entries.iter().all(|(known, _)| known != name) {
        entries.push((name.to_owned(), schema.clone()));
    }
}
