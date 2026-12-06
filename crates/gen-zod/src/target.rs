//! The `zod` target as the registry holds it: its row of the validators library.

use seampact_family_validators::{ValidatorsLibrary, plan_validators_layout};
use seampact_target::LinkKind;

use crate::generate::generate_validators;
use crate::layout::ZOD_VALIDATOR_STYLE;

/// The kinds the target provides: the `validators` link, in the `standard-schema` style.
const PROVIDED: &[(LinkKind, seampact_target::LinkStyle)] =
    &[(LinkKind::Validators, ZOD_VALIDATOR_STYLE)];

/// The `zod` row of the validators library.
pub(crate) const ZOD_LIBRARY: ValidatorsLibrary = ValidatorsLibrary {
    id: "zod",
    style: ZOD_VALIDATOR_STYLE,
    provided: PROVIDED,
    plan_layout: plan_validators_layout,
    generate: generate_validators,
};
