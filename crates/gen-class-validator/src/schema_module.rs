//! The Standard Schema adapter of each schema planned in one direction, built once at module load
//! over its DTO.

use indexmap::IndexSet;
use seampact_family_typescript::string_literal;
use seampact_family_validators::ModuleSource;
use seampact_plan::SchemaDirection;
use seampact_plan::validators::SchemaPlan;
use seampact_target::TargetFailure;

use crate::layout::{ADAPTER_IMPORT, dto_class_name, dto_module, dto_namespace};
use seampact_family_validators::NamespaceImport;

/// The module source of the schema adapters of one direction.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a validator name does not end in `Schema`.
pub fn schema_module_source(
    direction: SchemaDirection,
    plans: &[SchemaPlan],
) -> Result<ModuleSource, TargetFailure> {
    let dtos = dto_namespace(direction);
    let mut declarations: Vec<String> = Vec::new();

    for plan in plans {
        declarations.push(format!(
            "export const {} = {}.dtoSchema({dtos}.{}, {});",
            plan.export_name,
            ADAPTER_IMPORT.name,
            dto_class_name(&plan.export_name)?,
            string_literal(direction.as_str())
        ));
    }

    Ok(ModuleSource {
        declarations,
        wire_checks: IndexSet::new(),
        namespaces: vec![
            ADAPTER_IMPORT.namespace(),
            NamespaceImport {
                name: dtos.to_owned(),
                module: dto_module(direction).to_owned(),
            },
        ],
    })
}
