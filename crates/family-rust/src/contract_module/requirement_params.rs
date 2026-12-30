//! The parameters an operation gives with each right and rule it asks, for itself or for a member of its body.

use seampact_ir::{Direction, Operation, Requirement, SchemaId};
use seampact_json::{JsonValue, stringify_json};
use seampact_target::IrLocation;

use super::ContractModule;
use super::templates::text_value;
use crate::rust_expression::Expression;

/// The table of the parameters of the requirement `index` of the operation whose tables start with `prefix`.
#[must_use]
pub fn requirement_params_table(prefix: &str, index: usize) -> String {
    format!("{prefix}_REQUIRES_{index}_PARAMS")
}

/// The table of the parameters of the field right `index` of the operation whose tables start with `prefix`. Only those
/// of a member of the request have one.
#[must_use]
pub fn field_right_params_table(prefix: &str, index: usize) -> String {
    format!("{prefix}_FIELD_RIGHTS_{index}_PARAMS")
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

            self.params_table(
                &requirement_params_table(prefix, index),
                params.as_ref(),
                schema,
                &at.below_index("requires", index),
            );
        }
    }

    /// Writes the parameters of the right of each restricted member of the request of `operation` that gives some.
    pub(super) fn field_right_params(
        &mut self,
        operation: &Operation,
        prefix: &str,
        at: &IrLocation,
    ) {
        for (index, field_right) in operation.field_rights.iter().enumerate() {
            if field_right.direction != Direction::Input {
                continue;
            }

            let right = self.ir.rights.get(field_right.right.as_str());

            self.params_table(
                &field_right_params_table(prefix, index),
                field_right.params.as_ref(),
                right.and_then(|right| right.params.as_ref()),
                &at.below_index("fieldRights", index),
            );
        }
    }

    /// Writes the table `name` of `params`, given at `at` as a value of `schema`; nothing without parameters.
    fn params_table(
        &mut self,
        name: &str,
        params: Option<&JsonValue>,
        schema: Option<&SchemaId>,
        at: &IrLocation,
    ) {
        let Some(params) = params else {
            return;
        };
        let Some(schema) = schema else {
            self.refusals.inconsistent(
                "requirement.params.undeclared",
                "A requirement gives parameters its right or rule does not declare",
                &at.below(&["params"]),
            );

            return;
        };
        // A name `RustNames` lacks was refused there.
        let Some(type_name) = self.names.schema_types.get(schema.as_str()) else {
            return;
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
            name,
            "ContractParams",
            &format!("schemas::{type_name}"),
            |writer, head| value.write_after(writer, head),
        );
    }
}
