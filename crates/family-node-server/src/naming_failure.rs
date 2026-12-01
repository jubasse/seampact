//! A name the naming rules cannot derive, as the internal error it is.

use seampact_diagnostics::InternalError;
use seampact_naming::NamingError;
use seampact_target::TargetFailure;

/// The internal failure of a naming error.
pub(crate) fn naming_failure(error: &NamingError) -> TargetFailure {
    InternalError::new(error.to_string()).into()
}
