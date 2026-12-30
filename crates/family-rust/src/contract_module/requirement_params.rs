//! The parameters an operation gives with each right and rule it asks.

use seampact_ir::{Operation, Requirement};
use seampact_json::stringify_json;
use seampact_target::IrLocation;

use super::ContractModule;
use super::templates::text_value;
use crate::rust_expression::Expression;

/// The table of the parameters of the requirement `index` of the operation whose tables start with `prefix`.
#[must_use]
pub fn requirement_params_table(prefix: &str, index: usize) -> String {
    format!("{prefix}_REQUIRES_{index}_PARAMS")
}

impl ContractModule<'_> {
    /// Writes the parameters of each requirement of `operation` that gives some.
    pub(super) fn requirement_params(
        &mut self,
        operation: &Operation,
        prefix: &str,
        at: &IrLocation,
    ) {
        for (index, requirement) in operation.requires.iter().enumerate() {
            let (params, schema) = match requirement {
                Requirement::Right(asked) => {
                    let right = self.ir.rights.get(asked.right.as_str());

                    (&asked.params, right.and_then(|right| right.params.as_ref()))
                }
                Requirement::Rule(asked) => {
                    let rule = self.ir.rules.get(asked.rule.as_str());

                    (&asked.params, rule.and_then(|rule| rule.params.as_ref()))
                }
                // `hooks_module` refuses it.
                Requirement::Unknown(_) => continue,
            };
            let Some(params) = params else {
                continue;
            };
            let Some(schema) = schema else {
                self.refusals.inconsistent(
                    "requirement.params.undeclared",
                    "A requirement gives parameters its right or rule does not declare",
                    &at.below_index("requires", index).below(&["params"]),
                );

                continue;
            };
            // A name `RustNames` lacks was refused there.
            let Some(type_name) = self.names.schema_types.get(schema.as_str()) else {
                continue;
            };
            let value = Expression::call(
                "ContractParams::new",
                vec![
                    text_value(&stringify_json(params)),
                    Expression::text(format!("schemas::{type_name}::from_input")),
                ],
            );

            self.writer.blank_line();
            self.writer.generic_declaration(
                &requirement_params_table(prefix, index),
                "ContractParams",
                &format!("schemas::{type_name}"),
                |writer, head| value.write_after(writer, head),
            );
        }
    }
}
