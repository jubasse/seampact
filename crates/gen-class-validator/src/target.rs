//! The `class-validator` target as the registry holds it: its row of the validators library.

use seampact_family_validators::{ValidatorsGeneration, ValidatorsLibrary, plan_validators_layout};
use seampact_target::LinkKind;

use crate::generate::generate_validators;
use crate::layout::CLASS_VALIDATOR_STYLE;

/// The kinds the target provides: the `validators` link, in the `class-validator` style.
const PROVIDED: &[(LinkKind, seampact_target::LinkStyle)] =
    &[(LinkKind::Validators, CLASS_VALIDATOR_STYLE)];

/// The `class-validator` row of the validators library.
pub(crate) const CLASS_VALIDATOR_LIBRARY: ValidatorsLibrary = ValidatorsLibrary {
    id: "class-validator",
    style: CLASS_VALIDATOR_STYLE,
    provided: PROVIDED,
    plan_layout: plan_validators_layout,
    generation: ValidatorsGeneration::Own(generate_validators),
};
