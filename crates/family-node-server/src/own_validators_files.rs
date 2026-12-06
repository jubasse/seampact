//! A server target's own validator library: its support module, which exports the adapter that
//! wraps each rendered validator into a Standard Schema, and the rendering of an object and of an
//! operation input as plain data.

use indexmap::{IndexMap, IndexSet};
use seampact_family_typescript::{ImportClause, import_statement, module_path};
use seampact_family_validators::{
    ModuleSource, OPERATION_INPUT_MODULE, WIRE_CHECKS_MODULE, WIRE_CHECKS_SOURCE, index_file,
    module_contents, schema_module, validators_descriptor,
};
use seampact_ir::ContractIr;
use seampact_json::{JsonValue, stringify_json};
use seampact_plan::SchemaDirection;
use seampact_plan::validators::{
    ObjectPlan, OperationInputPlan, SchemaPlan, SchemasById, ValidatorsPlan,
};
use seampact_target::{
    GeneratedFile, ImportSpecifierStyle, LinkStyle, Refusal, Refused, TargetFailure,
    ValidatorsDescriptor, relative_module_specifier,
};

use crate::boundary_files::OwnValidators;

/// A server target's own validator library.
pub trait OwnValidatorsLibrary {
    /// The module, relative to the validators directory, that holds the support source.
    fn support_module(&self) -> &str;

    /// The source of the support module.
    fn support_source(&self) -> &str;

    /// The support module's export that wraps a rendered validator.
    fn adapter_export(&self) -> &str;

    /// The data of one object validator.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a plan the library cannot render.
    fn object_validator(
        &self,
        object: &ObjectPlan,
        schemas: &SchemasById<'_>,
    ) -> Result<JsonValue, TargetFailure>;

    /// The data of one operation input validator.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a plan the library cannot render.
    fn operation_input_validator(
        &self,
        operation: &OperationInputPlan,
        schemas: &SchemasById<'_>,
    ) -> Result<JsonValue, TargetFailure>;
}

/// A module and the declarations it holds.
struct ModuleDeclarations {
    module: &'static str,
    declarations: Vec<String>,
}

/// A planning result with its refusals apart: a refusal becomes the `Err` of the inner result,
/// every other failure goes up.
///
/// # Errors
///
/// The [`TargetFailure::Internal`] of `planned`.
pub fn planned_or_refused(
    planned: Result<ValidatorsPlan, TargetFailure>,
) -> Result<Result<ValidatorsPlan, Refused>, TargetFailure> {
    match planned {
        Ok(plan) => Ok(Ok(plan)),
        Err(TargetFailure::Refused(refused)) => Ok(Err(refused)),
        Err(failure) => Err(failure),
    }
}

/// The validators a server target writes in its own library, under the boundary's `validators/`
/// directory when the entry gives no `validators` link: the schemas of each direction, one input
/// validator per operation, the support module and the generated wire checks. Every refusal of
/// the plan applies: they are pushed and nothing returns.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a plan the library cannot render or a layout that lacks a name
/// of the IR.
pub fn own_validators_files(
    ir: &ContractIr,
    planned: Result<ValidatorsPlan, Refused>,
    library: &dyn OwnValidatorsLibrary,
    style: ImportSpecifierStyle,
    refusals: &mut Vec<Refusal>,
) -> Result<Option<OwnValidators>, TargetFailure> {
    let plan = match planned {
        Ok(plan) => plan,
        Err(Refused(planned_refusals)) => {
            refusals.extend(planned_refusals);

            return Ok(None);
        }
    };

    let input_schemas = schemas_by_id(&plan.schema_modules.input);
    let output_schemas = schemas_by_id(&plan.schema_modules.output);
    let modules = [
        ModuleDeclarations {
            module: schema_module(SchemaDirection::Input),
            declarations: schema_declarations(&plan.schema_modules.input, &input_schemas, library)?,
        },
        ModuleDeclarations {
            module: schema_module(SchemaDirection::Output),
            declarations: schema_declarations(
                &plan.schema_modules.output,
                &output_schemas,
                library,
            )?,
        },
        ModuleDeclarations {
            module: OPERATION_INPUT_MODULE,
            declarations: operation_declarations(&plan.operation_inputs, &input_schemas, library)?,
        },
    ];

    let mut files: Vec<GeneratedFile> = Vec::new();

    for ModuleDeclarations {
        module,
        declarations,
    } in modules
    {
        let source = ModuleSource {
            declarations,
            wire_checks: IndexSet::new(),
            namespaces: Vec::new(),
        };
        let specifier =
            relative_module_specifier(&module_path(module), library.support_module(), style);
        let adapter_import =
            import_statement(ImportClause::Named(library.adapter_export()), &specifier);

        if let Some(contents) = module_contents(module, &source, &adapter_import, style) {
            files.push(GeneratedFile {
                path: module_path(module),
                contents,
            });
        }
    }

    files.push(GeneratedFile {
        path: module_path(library.support_module()),
        contents: library.support_source().to_owned(),
    });
    files.push(GeneratedFile {
        path: module_path(WIRE_CHECKS_MODULE),
        contents: WIRE_CHECKS_SOURCE.to_owned(),
    });

    let index = index_file(&files, style);
    let descriptor: ValidatorsDescriptor =
        validators_descriptor(ir, &plan.layout, LinkStyle::StandardSchema)?;

    files.extend(index);

    Ok(Some(OwnValidators { files, descriptor }))
}

fn schemas_by_id(schemas: &[SchemaPlan]) -> SchemasById<'_> {
    schemas
        .iter()
        .map(|schema| (&schema.schema_id, schema))
        .collect::<IndexMap<_, _>>()
}

fn declaration(
    library: &dyn OwnValidatorsLibrary,
    export_name: &str,
    rendered: &JsonValue,
) -> String {
    format!(
        "export const {export_name} = {}({});",
        library.adapter_export(),
        stringify_json(rendered)
    )
}

fn schema_declarations(
    schemas: &[SchemaPlan],
    by_id: &SchemasById<'_>,
    library: &dyn OwnValidatorsLibrary,
) -> Result<Vec<String>, TargetFailure> {
    schemas
        .iter()
        .map(|schema| {
            let rendered = library.object_validator(&schema.object, by_id)?;

            Ok(declaration(library, &schema.export_name, &rendered))
        })
        .collect()
}

fn operation_declarations(
    operations: &[OperationInputPlan],
    by_id: &SchemasById<'_>,
    library: &dyn OwnValidatorsLibrary,
) -> Result<Vec<String>, TargetFailure> {
    operations
        .iter()
        .map(|operation| {
            let rendered = library.operation_input_validator(operation, by_id)?;

            Ok(declaration(library, &operation.export_name, &rendered))
        })
        .collect()
}

#[cfg(test)]
mod tests;
