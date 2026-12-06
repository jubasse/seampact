//! The `yup` target as the registry holds it: its row of the validators library.

use seampact_family_validators::{
    SupportModule, ValidatorsGeneration, ValidatorsLibrary, ValidatorsRendering,
    plan_validators_layout,
};
use seampact_ir::ContractIr;
use seampact_plan::validators::{ValidatorsLayout, plan_validators_within_wire_names};
use seampact_target::{LinkKind, TargetFailure};

use crate::layout::YUP_VALIDATOR_STYLE;
use crate::operation_input::operation_input_module_source;
use crate::path_keys::YUP_WIRE_NAME_LIMIT;
use crate::schema_module::schema_module_source;
use crate::yup_support::{YUP_SUPPORT_MODULE, YUP_SUPPORT_SOURCE, library_imports};

/// The kinds the target provides: the `validators` link, in the `yup` style.
const PROVIDED: &[(LinkKind, seampact_target::LinkStyle)] =
    &[(LinkKind::Validators, YUP_VALIDATOR_STYLE)];

/// The `yup` row of the validators library.
pub(crate) const YUP_LIBRARY: ValidatorsLibrary = ValidatorsLibrary {
    id: "yup",
    style: YUP_VALIDATOR_STYLE,
    provided: PROVIDED,
    plan_layout: plan_layout_within_wire_names,
    generation: ValidatorsGeneration::Shared(ValidatorsRendering {
        plan: plan_within_wire_names,
        schema_module_source,
        operation_input_module_source,
        library_imports,
        support: Some(SupportModule {
            module: YUP_SUPPORT_MODULE,
            source: YUP_SUPPORT_SOURCE,
        }),
    }),
};

fn plan_layout_within_wire_names(ir: &ContractIr) -> Result<ValidatorsLayout, TargetFailure> {
    let layout = plan_validators_layout(ir)?;

    Ok(plan_validators_within_wire_names(ir, layout, &YUP_WIRE_NAME_LIMIT)?.layout)
}

fn plan_within_wire_names(
    ir: &ContractIr,
    layout: ValidatorsLayout,
) -> Result<seampact_plan::validators::ValidatorsPlan, TargetFailure> {
    plan_validators_within_wire_names(ir, layout, &YUP_WIRE_NAME_LIMIT)
}
