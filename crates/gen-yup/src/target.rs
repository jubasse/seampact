//! The `yup` target as the registry holds it: its row of the validators library.

use seampact_family_validators::{ValidatorsLibrary, plan_validators_layout};
use seampact_ir::ContractIr;
use seampact_plan::validators::{ValidatorsLayout, plan_validators_within_wire_names};
use seampact_target::{LinkKind, TargetFailure};

use crate::generate::generate_validators;
use crate::layout::YUP_VALIDATOR_STYLE;
use crate::path_keys::YUP_WIRE_NAME_LIMIT;

/// The kinds the target provides: the `validators` link, in the `yup` style.
const PROVIDED: &[(LinkKind, seampact_target::LinkStyle)] =
    &[(LinkKind::Validators, YUP_VALIDATOR_STYLE)];

/// The `yup` row of the validators library.
pub(crate) const YUP_LIBRARY: ValidatorsLibrary = ValidatorsLibrary {
    id: "yup",
    style: YUP_VALIDATOR_STYLE,
    provided: PROVIDED,
    plan_layout: plan_layout_within_wire_names,
    generate: generate_validators,
};

fn plan_layout_within_wire_names(ir: &ContractIr) -> Result<ValidatorsLayout, TargetFailure> {
    let layout = plan_validators_layout(ir)?;

    Ok(plan_validators_within_wire_names(ir, layout, &YUP_WIRE_NAME_LIMIT)?.layout)
}
