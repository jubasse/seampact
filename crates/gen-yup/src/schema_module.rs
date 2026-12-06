//! The yup validators of the schemas planned in one direction, in the plan's dependency order.

use seampact_family_validators::{LibraryModuleSource, RulesMode};
use seampact_plan::validators::SchemaPlan;
use seampact_target::TargetFailure;

use crate::module_rendering::{ModuleRendering, SchemaReference};
use crate::validator_expression::object_expression;

/// The module source of the schema validators of one direction.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan reaches the renderer.
pub fn schema_module_source(
    plans: &[SchemaPlan],
    rules: RulesMode,
) -> Result<LibraryModuleSource, TargetFailure> {
    let mut rendering = ModuleRendering::new(rules, SchemaReference::Bare);
    let mut declarations: Vec<String> = Vec::new();

    for plan in plans {
        declarations.push(format!(
            "export const {} = {};",
            plan.export_name,
            object_expression(&plan.object, &mut rendering)?
        ));
    }

    Ok(rendering.source(declarations))
}
