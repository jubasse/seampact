//! The errors type of an operation: one object per declared error, or `never`.

use seampact_family_typescript::require_name;
use seampact_ir::Operation;
use seampact_json::{JsonValue, stringify_json};
use seampact_target::{IrLocation, TargetFailure, refuse_inconsistent_ir};

use crate::refusal_code;
use crate::type_expression::{REFUSED_TYPE, TypeContext, schema_type_reference};

/// The declaration of the errors type of `operation`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout lacks a name of the IR it was planned from.
pub fn operation_errors_declaration(
    operation: &Operation,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    let mut variants: Vec<String> = Vec::new();

    for (index, error) in operation.errors.iter().enumerate() {
        let error_location = location.below(&["errors", &index.to_string()]);

        let Some(declaration) = context.ir.errors.get(error.code.as_str()) else {
            context.refusals.push(refuse_inconsistent_ir(
                refusal_code::ERROR_CODE_UNDECLARED,
                &format!(
                    "The error code '{}' is not in the errors registry",
                    error.code
                ),
                &error_location.below(&["code"]),
            ));
            variants.push(REFUSED_TYPE.to_owned());

            continue;
        };

        let mut members = vec![
            format!("status: {};", declaration.http.status),
            format!(
                "code: {};",
                stringify_json(&JsonValue::text(error.code.as_str()))
            ),
        ];

        if let Some(params) = &declaration.params {
            let params_location =
                IrLocation::root().below(&["errors", error.code.as_str(), "params"]);
            let params_type = schema_type_reference(params.as_str(), &params_location, context)?;

            members.push(format!("params: {params_type};"));
        }

        variants.push(format!("{{ {} }}", members.join(" ")));
    }

    let type_name = &require_name(&context.layout.operation_type_names, &operation.id)?.errors;
    let union = if variants.is_empty() {
        "never".to_owned()
    } else {
        variants.join(" | ")
    };

    Ok(format!("export type {type_name} = {union};"))
}
