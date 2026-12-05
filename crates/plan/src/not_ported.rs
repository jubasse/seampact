//! The one way a stub of a plan part answers until its brief ports the body.
//!
//! The native server planning that brief NP2 of the code-model note ports (the response header
//! entries and the identity response headers) answers an internal failure until then.

use seampact_diagnostics::InternalError;
use seampact_target::TargetFailure;

/// The failure a stub of the native server planning function `function` answers.
pub(crate) fn server_forms_not_ported(function: &'static str) -> TargetFailure {
    TargetFailure::Internal(InternalError::new(format!(
        "{function} is not ported yet: the native server planning comes with brief NP2"
    )))
}
