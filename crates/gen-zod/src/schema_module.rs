//! The zod validators of the schemas planned in one direction, in the plan's dependency order.

use seampact_family_validators::{LibraryModuleSource, ModuleSource, RulesMode};
use seampact_plan::validators::SchemaPlan;
use seampact_target::TargetFailure;

use crate::validator_expression::{SchemaReference, ZodRenderContext, object_expression};

/// The module source of the schema validators of one direction.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan reaches the renderer.
pub fn schema_module_source(
    plans: &[SchemaPlan],
    rules: RulesMode,
) -> Result<LibraryModuleSource, TargetFailure> {
    let mut context = ZodRenderContext::new(rules, SchemaReference::Bare);
    let mut declarations: Vec<String> = Vec::new();

    for plan in plans {
        declarations.push(format!(
            "export const {} = {};",
            plan.export_name,
            object_expression(&plan.object, &mut context)?
        ));
    }

    let (wire_checks, _) = context.into_used();

    Ok(LibraryModuleSource::without_support(ModuleSource {
        declarations,
        wire_checks,
        namespaces: Vec::new(),
    }))
}
