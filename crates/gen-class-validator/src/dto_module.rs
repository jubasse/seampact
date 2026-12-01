//! The DTO classes of the schemas planned in one direction, in the plan's dependency order. Each
//! is a plain class with no class-level constraint, so a subclass keeps every check (A45).

use indexmap::IndexSet;
use seampact_diagnostics::InternalError;
use seampact_family_validators::{ModuleSource, RulesMode};
use seampact_plan::SchemaDirection;
use seampact_plan::validators::{SchemaPlan, UnknownKeys};
use seampact_target::TargetFailure;

use crate::dto_field::{DtoReference, DtoRenderContext, field_declaration};
use crate::layout::{CONSTRAINTS_IMPORT, dto_class_name};

/// A module's declarations, what it imports beside the libraries, and the library import lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DtoModuleSource {
    /// The declarations and the modules they import.
    pub source: ModuleSource,
    /// The import lines of the libraries the decorators use.
    pub library_imports: String,
}

/// The adapter of each direction refuses or strips unknown keys through its validation options,
/// for every DTO.
const fn direction_policy(direction: SchemaDirection) -> UnknownKeys {
    match direction {
        SchemaDirection::Input => UnknownKeys::Refuse,
        SchemaDirection::Output => UnknownKeys::Strip,
    }
}

/// The module source of the DTO classes of one direction.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a plan has a policy the adapter cannot apply, or a refused
/// plan reaches the renderer.
pub fn dto_module_source(
    direction: SchemaDirection,
    plans: &[SchemaPlan],
    rules: RulesMode,
) -> Result<DtoModuleSource, TargetFailure> {
    let mut context = DtoRenderContext::new(rules, DtoReference::Bare);
    let mut declarations: Vec<String> = Vec::new();

    for plan in plans {
        let policy = direction_policy(direction);

        if plan.object.unknown_keys != policy {
            return Err(InternalError::new(format!(
                "codegen-class-validator: the {} schema '{}' is planned to {} unknown keys; its adapter can only {} them.",
                direction.as_str(),
                plan.schema_id.as_str(),
                plan.object.unknown_keys.as_str(),
                policy.as_str()
            ))
            .into());
        }

        let mut members: Vec<String> = Vec::new();

        for field in &plan.object.fields {
            members.push(field_declaration(field, &mut context)?);
        }

        declarations.push(class_declaration(
            &dto_class_name(&plan.export_name)?,
            &members,
            None,
        ));
    }

    Ok(DtoModuleSource {
        source: ModuleSource {
            declarations,
            wire_checks: IndexSet::new(),
            namespaces: vec![CONSTRAINTS_IMPORT.namespace()],
        },
        library_imports: context.import_lines(),
    })
}

/// A class with `members`, one blank line apart.
pub fn class_declaration(
    class_name: &str,
    members: &[String],
    extends_class: Option<&str>,
) -> String {
    let heritage = extends_class.map_or_else(String::new, |class| format!(" extends {class}"));

    format!(
        "export class {class_name}{heritage} {{\n{}\n}}",
        members.join("\n\n")
    )
}
