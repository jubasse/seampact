//! The one way the api-declarations builder refuses a declaration form no language has a body for
//! yet: a Java record (brief J1), a Python dataclass or base enum (brief Y1).

use seampact_diagnostics::InternalError;
use seampact_target::TargetFailure;

/// The failure the builder function `function` answers for a form it has no body for.
pub(crate) fn builder_not_ported(function: &'static str) -> TargetFailure {
    TargetFailure::Internal(InternalError::new(format!(
        "{function} only builds the PHP forms (a promoted-constructor class, a backed enum): the Java and Python forms come with briefs J1 and Y1"
    )))
}
