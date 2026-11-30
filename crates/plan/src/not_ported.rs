//! The one way a stub of a plan part answers until its brief ports the body.

use seampact_diagnostics::InternalError;
use seampact_target::TargetFailure;

/// The failure a stub of the TypeScript validators plan function `function` answers.
pub(crate) fn validators_plan_not_ported(function: &'static str) -> TargetFailure {
    TargetFailure::Internal(InternalError::new(format!(
        "{function} is not ported yet: the validators plan comes with brief V1"
    )))
}
