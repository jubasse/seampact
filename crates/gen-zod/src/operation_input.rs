//! The zod input validator of each planned operation, a `z.object` of its request members.

use seampact_family_validators::{
    LibraryModuleSource, ModuleSource, NamespaceImport, RulesMode, schema_module,
};
use seampact_plan::SchemaDirection;
use seampact_plan::validators::{BodyPlan, OperationInputPlan};
use seampact_target::TargetFailure;

use crate::validator_expression::{
    INPUT_SCHEMAS_NAMESPACE, SchemaReference, ZodRenderContext, field_members, object_expression,
    validator_expression,
};

/// The module source of the operation input validators.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan reaches the renderer.
pub fn operation_input_module_source(
    plans: &[OperationInputPlan],
    rules: RulesMode,
) -> Result<LibraryModuleSource, TargetFailure> {
    let mut context = ZodRenderContext::new(rules, SchemaReference::InputNamespace);
    let mut declarations: Vec<String> = Vec::new();

    for plan in plans {
        declarations.push(operation_declaration(plan, &mut context)?);
    }

    let (wire_checks, uses_input_schemas) = context.into_used();
    let namespaces = if uses_input_schemas {
        vec![NamespaceImport {
            name: INPUT_SCHEMAS_NAMESPACE.to_owned(),
            module: schema_module(SchemaDirection::Input).to_owned(),
        }]
    } else {
        Vec::new()
    };

    Ok(LibraryModuleSource::without_support(ModuleSource {
        declarations,
        wire_checks,
        namespaces,
    }))
}

fn operation_declaration(
    plan: &OperationInputPlan,
    context: &mut ZodRenderContext,
) -> Result<String, TargetFailure> {
    let mut members: Vec<String> = Vec::new();

    if let Some(path) = &plan.path {
        members.push(format!("path: {},", object_expression(path, context)?));
    }

    members.push(format!(
        "query: {},",
        object_expression(&plan.query, context)?
    ));

    if let Some(headers) = &plan.headers {
        members.push(format!(
            "headers: {},",
            object_expression(headers, context)?
        ));
    }

    if let Some(body) = &plan.body {
        members.push(format!("body: {},", body_validator(body, context)?));
    }

    Ok(format!(
        "export const {} = z.object({{\n{}\n}});",
        plan.export_name,
        members.join("\n")
    ))
}

fn body_validator(
    body: &BodyPlan,
    context: &mut ZodRenderContext,
) -> Result<String, TargetFailure> {
    let schema_validator = validator_expression(&body.r#type, context)?;

    if body.proof_fields.is_empty() {
        return Ok(schema_validator);
    }

    Ok(format!(
        "{schema_validator}.extend({{\n{}\n}})",
        field_members(&body.proof_fields, context)?
    ))
}
