//! The steps every PHP target runs before it writes a file: the artefact switches, the forms the
//! entry keeps and the refusals of the ones it does not generate.

use seampact_code_model::ApiLayout;
use seampact_ir::ContractIr;
use seampact_plan::Collected;
use seampact_plan::server_forms::{KeptForms, KeptFormsRequest, Refusals, plan_kept_forms};
use seampact_target::{GenerateInput, Refused, TargetFailure};

use crate::options::PhpOptions;
use crate::php_framework::PhpFramework;

/// What a PHP target plans before it writes its classes.
#[derive(Debug, Clone)]
pub struct PhpPlan {
    /// The forms the entry keeps.
    pub kept: KeptForms,
    /// The class of each schema, enum, error and operation part, with every name claimed once.
    pub layout: ApiLayout,
}

/// Plans the kept forms of the entry and the layout of its classes under `namespace`, and
/// collects the refusals of the switches, of the forms the target waits to generate and of the
/// names two forms take; a user fault is a refusal in the result, never a failure.
///
/// `namespace` is the PSR-4 namespace of the entry's output directory; without one the layout
/// cannot be named, so the plan is refused when something is refused already and an internal
/// failure otherwise.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the kept forms cannot be planned, when a name the IR should
/// not hold reaches the layout, and when `namespace` is `None` and nothing is refused.
pub(crate) fn php_generate_prelude(
    framework: &PhpFramework,
    input: &GenerateInput<'_, PhpOptions>,
    namespace: Option<&str>,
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

    let Some(namespace) = namespace else {
        return if found.is_empty() {
            Err(namespace_not_available())
        } else {
            Err(Refused(found).into())
        };
    };

    let layout = plan_layout(input.ir, namespace, &kept.plan, row.id)?;

    found.extend(layout.refusals);

    Ok(Collected {
        plan: PhpPlan {
            kept: kept.plan,
            layout: layout.plan,
        },
        refusals: found,
    })
}

/// The layout of the classes of the kept forms of `ir` under `namespace`, with the refusals of
/// the names two forms take.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub(crate) fn plan_layout(
    ir: &ContractIr,
    namespace: &str,
    kept: &KeptForms,
    target: seampact_target::TargetId,
) -> Result<Collected<ApiLayout>, TargetFailure> {
    let mut refusals = Refusals::new(target);
    let layout = ApiLayout::new(ir, namespace, kept, &mut refusals)?;

    Ok(Collected {
        plan: layout,
        refusals: refusals.into_refusals(),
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

fn namespace_not_available() -> TargetFailure {
    seampact_diagnostics::InternalError::new(
        "php_generate_prelude has no PSR-4 namespace to name the api's classes under: the run planning sets it on the generate request of a PHP target",
    )
    .into()
}

#[cfg(test)]
mod tests {
    use seampact_plan::server_forms::{KeptFormsRequest, plan_kept_forms};
    use seampact_target::TargetId;
    use seampact_target_testing::{TestResult, reference_ir};

    use super::*;

    const TARGET: TargetId = TargetId::new("laravel");

    #[test]
    fn the_layout_names_the_classes_of_the_kept_forms_under_the_namespace() -> TestResult {
        let ir = reference_ir("tasks")?;
        let kept = plan_kept_forms(
            &ir,
            &KeptFormsRequest {
                target: TARGET,
                releases: &[],
            },
        )?;
        let layout = plan_layout(&ir, "App\\Generated\\Api", &kept.plan, TARGET)?;

        assert_eq!(layout.refusals, Vec::new());
        assert_eq!(
            layout.plan.schema_class("Task"),
            Some("App\\Generated\\Api\\Schemas\\Task")
        );
        assert_eq!(
            layout
                .plan
                .operation("getTask")
                .map(|names| names.input.as_str()),
            Some("App\\Generated\\Api\\GetTaskInput")
        );

        Ok(())
    }
}
