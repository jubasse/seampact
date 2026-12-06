//! The yup input validator of each planned operation, a Standard Schema over a `yup.object` of
//! its request members.

use seampact_family_validators::{LibraryModuleSource, NamespaceImport, RulesMode, schema_module};
use seampact_plan::SchemaDirection;
use seampact_plan::validators::{BodyPlan, OperationInputPlan};
use seampact_target::TargetFailure;

use crate::module_rendering::{INPUT_SCHEMAS_NAMESPACE, ModuleRendering, SchemaReference};
use crate::validator_expression::{field_members, object_expression, validator_expression};
use crate::yup_support::STANDARD_SCHEMA_OF;

/// The module source of the operation input validators.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan reaches the renderer.
pub fn operation_input_module_source(
    plans: &[OperationInputPlan],
    rules: RulesMode,
) -> Result<LibraryModuleSource, TargetFailure> {
    let mut rendering = ModuleRendering::new(rules, SchemaReference::InputNamespace);
    let mut declarations: Vec<String> = Vec::new();

    for plan in plans {
        declarations.push(operation_declaration(plan, &mut rendering)?);
    }

    if rendering.uses_input_schemas {
        rendering.namespaces.push(NamespaceImport {
            name: INPUT_SCHEMAS_NAMESPACE.to_owned(),
            module: schema_module(SchemaDirection::Input).to_owned(),
        });
    }

    Ok(rendering.source(declarations))
}

fn operation_declaration(
    plan: &OperationInputPlan,
    context: &mut ModuleRendering,
) -> Result<String, TargetFailure> {
    let mut members: Vec<String> = Vec::new();

    if let Some(path) = &plan.path {
        members.push(format!(
            "path: {}.defined(),",
            object_expression(path, context)?
        ));
    }

    members.push(format!(
        "query: {}.defined(),",
        object_expression(&plan.query, context)?
    ));

    if let Some(headers) = &plan.headers {
        members.push(format!(
            "headers: {}.defined(),",
            object_expression(headers, context)?
        ));
    }

    if let Some(body) = &plan.body {
        members.push(format!(
            "body: {}.defined(),",
            body_validator(body, context)?
        ));
    }

    Ok(format!(
        "export const {} = {}(yup.object({{\n{}\n}}));",
        plan.export_name,
        context.support_name(STANDARD_SCHEMA_OF),
        members.join("\n")
    ))
}

fn body_validator(body: &BodyPlan, context: &mut ModuleRendering) -> Result<String, TargetFailure> {
    let schema_validator = validator_expression(&body.r#type, context)?;

    if body.proof_fields.is_empty() {
        return Ok(schema_validator);
    }

    Ok(format!(
        "{schema_validator}.shape({{\n{}\n}})",
        field_members(&body.proof_fields, context)?
    ))
}
