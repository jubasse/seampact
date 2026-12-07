//! A plan returned with the refusals found while building it.

use seampact_target::{Refusal, Refused, TargetFailure};

/// A plan and the refusals found while building it, for a target that adds refusals of its own
/// before it decides; a plan with a refusal is never rendered.
#[derive(Debug, Clone, PartialEq)]
pub struct Collected<Plan> {
    /// The plan, built in full even where a form was refused.
    pub plan: Plan,
    /// The refusals, in the order the plan walk found them.
    pub refusals: Vec<Refusal>,
}

/// The plan when nothing is refused, else every refusal.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with the refusals of `collected`.
pub fn refusal_gate<Plan>(collected: Collected<Plan>) -> Result<Plan, TargetFailure> {
    if collected.refusals.is_empty() {
        return Ok(collected.plan);
    }

    Err(Refused(collected.refusals).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collected(refusals: Vec<Refusal>) -> Collected<&'static str> {
        Collected {
            plan: "plan",
            refusals,
        }
    }

    #[test]
    fn a_plan_without_a_refusal_passes_the_gate() {
        assert!(matches!(refusal_gate(collected(Vec::new())), Ok("plan")));
    }

    #[test]
    fn a_plan_with_a_refusal_is_replaced_by_every_refusal() {
        let refusals = vec![
            Refusal::new("a.code", "first".to_owned(), "fix".to_owned()),
            Refusal::new("b.code", "second".to_owned(), "fix".to_owned()),
        ];

        let Err(TargetFailure::Refused(Refused(found))) = refusal_gate(collected(refusals.clone()))
        else {
            panic!("the gate let a refused plan through");
        };

        assert_eq!(found, refusals);
    }
}
