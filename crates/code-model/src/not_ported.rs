//! The one way a stub of the code model answers until its brief ports the body.
//!
//! The api-declarations builder comes with brief NB of the code-model note.

use seampact_diagnostics::InternalError;
use seampact_target::TargetFailure;

/// The failure a stub of the builder function `function` answers.
pub(crate) fn builder_not_ported(function: &'static str) -> TargetFailure {
    TargetFailure::Internal(InternalError::new(format!(
        "{function} is not ported yet: the api-declarations builder comes with brief NB"
    )))
}
