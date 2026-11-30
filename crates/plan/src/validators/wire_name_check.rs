//! The wire names a validator library cannot hold exactly, refused beside the shared plan.

use seampact_ir::ContractIr;
use seampact_target::{NotGeneratedForm, TargetFailure};

use crate::not_ported::validators_plan_not_ported;
use crate::validators::{ValidatorsLayout, ValidatorsPlan};

/// The wire names a validator library cannot hold exactly, such as one its issue paths cannot
/// tell from a nested path. A library writes it as a `static`.
#[derive(Debug, Clone, Copy)]
pub struct WireNameLimit {
    /// Whether the library cannot hold `wire_name` exactly.
    pub is_unsafe: fn(wire_name: &str) -> bool,
    /// The form each such name is refused as.
    pub form: NotGeneratedForm,
    /// The words of the refusal for one such name.
    pub description: fn(wire_name: &str) -> String,
}

/// The shared plan of `ir` under `layout`, or the shared refusals together with those of the
/// wire names `limit` refuses, without repeats, so that `generate` and `describe` report every
/// refusal at once.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with the refusals; [`TargetFailure::Internal`] when `layout` lacks
/// a name of `ir`.
pub fn plan_validators_within_wire_names(
    _ir: &ContractIr,
    _layout: ValidatorsLayout,
    _limit: &WireNameLimit,
) -> Result<ValidatorsPlan, TargetFailure> {
    Err(validators_plan_not_ported("planValidatorsWithinWireNames"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validators::validators_plan::tests::{
        assert_not_ported, empty_layout, reference_ir,
    };

    fn has_a_bracket(wire_name: &str) -> bool {
        wire_name.contains('[')
    }

    fn bracket_description(wire_name: &str) -> String {
        format!("The wire name '{wire_name}'")
    }

    static BRACKET_LIMIT: WireNameLimit = WireNameLimit {
        is_unsafe: has_a_bracket,
        form: NotGeneratedForm::WireNameYupPath,
        description: bracket_description,
    };

    #[test]
    fn the_plan_within_wire_names_is_an_internal_failure_until_ported() {
        let failure =
            plan_validators_within_wire_names(&reference_ir(), empty_layout(), &BRACKET_LIMIT)
                .unwrap_err();

        assert_not_ported(&failure, "planValidatorsWithinWireNames");
    }
}
