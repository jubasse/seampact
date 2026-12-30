//! The place of a parameter a plan has taken out of the list that declares it.

use std::ptr;

use seampact_ir::Param;
use seampact_target::IrLocation;

/// The place of `param`, one of the parameters `declared` at `at`.
#[must_use]
pub fn param_location(declared: &[Param], param: &Param, at: &IrLocation) -> IrLocation {
    declared
        .iter()
        .position(|candidate| ptr::eq(candidate, param))
        .map_or_else(|| at.clone(), |index| at.at_index(index))
}

#[cfg(test)]
mod tests {
    use seampact_target_testing::{TestResult, reference_ir_with};

    use super::*;

    #[test]
    fn a_parameter_is_found_at_its_index_even_beside_an_equal_one() -> TestResult {
        let ir = reference_ir_with("tasks", |_| Ok(()))?;
        let param = ir
            .operations
            .iter()
            .find_map(|operation| operation.params.path.first())
            .ok_or("the reference IR has no path parameter")?;
        let declared = [param.clone(), param.clone()];
        let at = IrLocation::root().below(&["params", "path"]);

        for (index, each) in declared.iter().enumerate() {
            assert_eq!(
                param_location(&declared, each, &at).member,
                format!("/params/path/{index}")
            );
        }

        Ok(())
    }
}
