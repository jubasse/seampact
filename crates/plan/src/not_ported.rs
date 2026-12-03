//! The one way a stub of a plan part answers until its brief ports the body.
//!
//! The front-queries plan comes with brief Q1: `queries::plan_queries` answers an internal
//! failure until then, and the helpers whose TypeScript cannot fail (the next-page rule, the
//! query names and their collision check) have no stub; `trace.tsv` holds their `pending:` lines.

use seampact_diagnostics::InternalError;
use seampact_target::TargetFailure;

/// The failure a stub of the TypeScript front-queries plan function `function` answers.
pub(crate) fn front_queries_plan_not_ported(function: &'static str) -> TargetFailure {
    TargetFailure::Internal(InternalError::new(format!(
        "{function} is not ported yet: the front-queries plan comes with brief Q1"
    )))
}
