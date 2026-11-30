//! A plan returned with the refusals found while building it.

use seampact_target::Refusal;

/// A plan and the refusals found while building it, for a target that adds refusals of its own
/// before it decides; a plan with a refusal is never rendered.
#[derive(Debug, Clone, PartialEq)]
pub struct Collected<Plan> {
    /// The plan, built in full even where a form was refused.
    pub plan: Plan,
    /// The refusals, in the order the plan walk found them.
    pub refusals: Vec<Refusal>,
}
