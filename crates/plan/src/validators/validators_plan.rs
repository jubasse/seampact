//! What every validators target writes for one api, and the entry points that plan it.

use seampact_ir::ContractIr;
use seampact_target::TargetFailure;

use crate::not_ported::validators_plan_not_ported;
use crate::validators::{OperationInputPlan, SchemaPlan, ValidatorsLayout};
use crate::{Collected, SchemaDirection};

/// What every validators target writes for one api, whatever its library: the planned names, the
/// schema validators of each direction and one input validator per operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatorsPlan {
    /// The planned names the plan was built with.
    pub layout: ValidatorsLayout,
    /// The schema validators of each direction module.
    pub schema_modules: SchemaModules,
    /// The input validator of each operation, in IR order.
    pub operation_inputs: Vec<OperationInputPlan>,
}

/// The schema validators of each direction module, each after the schemas it references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaModules {
    /// The input module's validators.
    pub input: Vec<SchemaPlan>,
    /// The output module's validators.
    pub output: Vec<SchemaPlan>,
}

impl SchemaModules {
    /// The validators of the `direction` module.
    #[must_use]
    pub fn in_direction(&self, direction: SchemaDirection) -> &[SchemaPlan] {
        match direction {
            SchemaDirection::Input => &self.input,
            SchemaDirection::Output => &self.output,
        }
    }
}

/// The plan of `ir` under `layout`, with the refusals found while building it, for a target that
/// adds refusals of its own to the shared ones. The family plans `layout` first: a layout
/// refusal leaves nothing to plan.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when `layout` lacks a name of `ir`, the layout of another IR.
pub fn plan_validators_collecting_refusals(
    _ir: &ContractIr,
    _layout: ValidatorsLayout,
) -> Result<Collected<ValidatorsPlan>, TargetFailure> {
    Err(validators_plan_not_ported(
        "planValidatorsCollectingRefusals",
    ))
}

/// The plan of `ir` under `layout`, or every refusal at once: a form the slice does not use is
/// refused by name, never approximated, so every validators target refuses the same forms. A
/// schema used in both directions is planned twice; its refusals are reported once.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with the refusals, without repeats; [`TargetFailure::Internal`]
/// when `layout` lacks a name of `ir`.
pub fn plan_validators(
    _ir: &ContractIr,
    _layout: ValidatorsLayout,
) -> Result<ValidatorsPlan, TargetFailure> {
    Err(validators_plan_not_ported("planValidators"))
}

#[cfg(test)]
pub(crate) mod tests {
    use indexmap::IndexMap;

    use super::*;

    pub(crate) fn reference_ir() -> ContractIr {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/expected/reference/ir/tasks.json"
        ))
        .unwrap();

        ContractIr::from_json_text(&text).unwrap()
    }

    pub(crate) fn empty_layout() -> ValidatorsLayout {
        ValidatorsLayout {
            schema_export_names: IndexMap::new(),
            schema_directions: IndexMap::new(),
            operation_export_names: IndexMap::new(),
        }
    }

    pub(crate) fn assert_not_ported(failure: &TargetFailure, function: &str) {
        let TargetFailure::Internal(error) = failure else {
            panic!("expected an internal failure, got {failure:?}");
        };

        assert!(
            error.what().starts_with(function),
            "{function}: {}",
            error.what()
        );
    }

    #[test]
    fn the_collecting_plan_is_an_internal_failure_until_ported() {
        let failure =
            plan_validators_collecting_refusals(&reference_ir(), empty_layout()).unwrap_err();

        assert_not_ported(&failure, "planValidatorsCollectingRefusals");
    }

    #[test]
    fn the_plan_is_an_internal_failure_until_ported() {
        let failure = plan_validators(&reference_ir(), empty_layout()).unwrap_err();

        assert_not_ported(&failure, "planValidators");
    }

    #[test]
    fn reads_the_schema_module_of_each_direction() {
        let input_plan = SchemaPlan {
            schema_id: seampact_ir::SchemaId::from_static("Task"),
            export_name: "TaskSchema".to_owned(),
            object: crate::validators::ObjectPlan {
                unknown_keys: crate::validators::UnknownKeys::Refuse,
                fields: Vec::new(),
            },
        };
        let modules = SchemaModules {
            input: vec![input_plan.clone()],
            output: Vec::new(),
        };

        assert_eq!(modules.in_direction(SchemaDirection::Input), [input_plan]);
        assert_eq!(
            modules.in_direction(SchemaDirection::Output),
            Vec::<SchemaPlan>::new()
        );
    }
}
