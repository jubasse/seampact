//! What every validators target writes for one api, and the entry points that plan it.

use seampact_ir::{ContractIr, OutputEnumForm};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, Refused, TargetFailure, refuse_not_generated_yet,
    refuse_unknown_value_at, without_repeats,
};

use crate::validators::operation_input_plan::plan_operation_inputs;
use crate::validators::schema_plan::plan_schema_module;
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
    ir: &ContractIr,
    layout: ValidatorsLayout,
) -> Result<Collected<ValidatorsPlan>, TargetFailure> {
    let mut refusals: Vec<Refusal> = Vec::new();

    refuse_api_forms(ir, &mut refusals);

    let schema_modules = SchemaModules {
        input: plan_schema_module(SchemaDirection::Input, ir, &layout, &mut refusals)?,
        output: plan_schema_module(SchemaDirection::Output, ir, &layout, &mut refusals)?,
    };
    let operation_inputs = plan_operation_inputs(ir, &layout, &mut refusals)?;

    Ok(Collected {
        plan: ValidatorsPlan {
            layout,
            schema_modules,
            operation_inputs,
        },
        refusals,
    })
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
    ir: &ContractIr,
    layout: ValidatorsLayout,
) -> Result<ValidatorsPlan, TargetFailure> {
    let collected = plan_validators_collecting_refusals(ir, layout)?;

    // A schema used in both directions is planned twice; its refusals are reported once.
    if !collected.refusals.is_empty() {
        return Err(Refused(without_repeats(collected.refusals)).into());
    }

    Ok(collected.plan)
}

fn refuse_api_forms(ir: &ContractIr, refusals: &mut Vec<Refusal>) {
    let output_enums_location = IrLocation::root().below(&["api", "wire", "outputEnums"]);

    match &ir.api.wire.output_enums {
        OutputEnumForm::Open => refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::WireOutputEnumsOpen,
            "Open output enums",
            &output_enums_location,
        )),
        OutputEnumForm::Unknown(value) => {
            refusals.push(refuse_unknown_value_at(
                &output_enums_location,
                value.as_str(),
            ));
        }
        OutputEnumForm::Enum => {}
    }

    for (enum_id, declaration) in &ir.enums {
        let location = IrLocation::enum_location(enum_id.as_str());

        if declaration.code_names.is_some() {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::EnumCodeNames,
                "An enum value's code name",
                &location.below(&["codeNames"]),
            ));
        }

        if declaration.fallback.is_some() {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::EnumFallback,
                "An open enum's fallback",
                &location.below(&["fallback"]),
            ));
        }
    }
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
