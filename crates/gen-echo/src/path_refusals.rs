//! The path segments echo cannot route as the contract writes them.

use seampact_ir::ContractIr;
use seampact_plan::routes::{contains_placeholder, is_whole_placeholder};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

const LITERAL_DESCRIPTION: &str =
    "A path segment holding '*', which echo reads as a wildcard and cannot escape,";
const MIXED_DESCRIPTION: &str =
    "A path segment that mixes a parameter and text, other than a '{name}:verb',";

/// Refuses each operation whose path holds a literal `*`, or mixes a parameter and text echo would read as part of the
/// parameter's name; `{name}:verb` is routed.
pub(crate) fn refuse_echo_segments(ir: &ContractIr, refusals: &mut Refusals) {
    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone()).below(&["path"]);
        let holds_star = operation
            .path
            .split('/')
            .any(|segment| segment.contains('*'));
        let is_mixed = operation.path.split('/').any(|segment| {
            contains_placeholder(segment)
                && !is_whole_placeholder(segment)
                && !is_parameter_before_verb(segment)
        });
        let refused = if holds_star {
            Some((NotGeneratedForm::PathSegmentLiteral, LITERAL_DESCRIPTION))
        } else if is_mixed {
            Some((NotGeneratedForm::PathSegmentMixed, MIXED_DESCRIPTION))
        } else {
            None
        };

        if let Some((form, description)) = refused {
            refusals.add_at_free_places(vec![refuse_not_generated_yet(form, description, &at)]);
        }
    }
}

/// Whether `segment` is one parameter followed by `:` and a text without another one.
fn is_parameter_before_verb(segment: &str) -> bool {
    segment
        .strip_prefix('{')
        .and_then(|after_open| after_open.split_once('}'))
        .and_then(|(_, after_close)| after_close.strip_prefix(':'))
        .is_some_and(|verb| !verb.is_empty() && !verb.contains('{'))
}
