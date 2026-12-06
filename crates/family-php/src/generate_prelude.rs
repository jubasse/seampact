//! The steps every PHP target runs before it writes a file: the artefact switches, the forms the
//! entry keeps and the refusals of the ones it does not generate.

use seampact_plan::Collected;
use seampact_plan::server_forms::{KeptForms, KeptFormsRequest, Refusals, plan_kept_forms};
use seampact_target::{GenerateInput, Refused, TargetFailure};

use crate::options::PhpOptions;
use crate::php_framework::PhpFramework;

/// What a PHP target plans before it lays its classes out.
#[derive(Debug, Clone)]
pub struct PhpPlan {
    /// The forms the entry keeps.
    pub kept: KeptForms,
}

/// Plans the kept forms of the entry and collects the refusals of the switches and forms the
/// target waits to generate; a user fault is a refusal in the result, never a failure.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the kept forms cannot be planned, and, once nothing is
/// refused, until brief NB ports the layout of the api's classes, which the layout step needs.
pub(crate) fn php_generate_prelude(
    framework: &PhpFramework,
    input: &GenerateInput<'_, PhpOptions>,
) -> Result<Collected<PhpPlan>, TargetFailure> {
    let row = &framework.row;
    let mut refusals = Refusals::new(row.id);

    row.artefact_switches()
        .read(input.artefacts, input.hook_check, &mut refusals);

    let kept = plan_kept_forms(
        input.ir,
        &KeptFormsRequest {
            target: row.id,
            releases: row.releases,
        },
    )?;
    let mut found = refusals.into_refusals();

    found.extend(kept.refusals);

    if found.is_empty() {
        return Err(layout_not_ported());
    }

    Ok(Collected {
        plan: PhpPlan { kept: kept.plan },
        refusals: found,
    })
}

/// The plan when nothing is refused, else every refusal.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with the refusals of `collected`.
pub(crate) fn refusal_gate(collected: Collected<PhpPlan>) -> Result<PhpPlan, TargetFailure> {
    if collected.refusals.is_empty() {
        return Ok(collected.plan);
    }

    Err(Refused(collected.refusals).into())
}

fn layout_not_ported() -> TargetFailure {
    seampact_diagnostics::InternalError::new(
        "php_generate_prelude is not ported yet: the layout of the api's classes comes with brief NB",
    )
    .into()
}
