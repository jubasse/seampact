//! The files of the `class-validator` target: the DTO classes and schema adapters of each
//! direction, the request DTO and adapter of each operation, and the copied runtime they share,
//! or every refusal at once: a form the slice does not use is refused by name, never approximated
//! (A47).

use seampact_family_typescript::{IndexedModule, api_index_source};
use seampact_family_validators::{
    INDEX_MODULE, ModuleSource, OPERATION_INPUT_MODULE, ValidatorsOptions, WIRE_CHECKS_MODULE,
    WIRE_CHECKS_SOURCE, module_contents, module_path, plan_validators_layout, schema_module,
    schema_namespace,
};
use seampact_plan::SchemaDirection;
use seampact_plan::validators::plan_validators_collecting_refusals;
use seampact_target::{
    GenerateInput, Generated, GeneratedFile, ImportSpecifierStyle, Refusal, Refused, TargetFailure,
    without_repeats,
};

use crate::dto_module::dto_module_source;
use crate::dto_refusals::refuse_dto_forms;
use crate::layout::{dto_module, dto_namespace};
use crate::operation_input::operation_input_module_source;
use crate::runtime_files::validator_runtime_files;
use crate::schema_module::schema_module_source;
use crate::target::VALIDATORS_ARTEFACT;

/// The directions the target writes, in the order it writes them.
const DIRECTIONS: [SchemaDirection; 2] = [SchemaDirection::Input, SchemaDirection::Output];

/// A module with what it declares and the library imports it starts with.
struct PlannedModule {
    module: &'static str,
    source: ModuleSource,
    library_imports: String,
}

/// Writes the DTOs, adapters and runtime of the api, or nothing when the artefact is off.
///
/// # Errors
///
/// Every refusal of the plan and of the DTO forms, without repeats, or
/// [`TargetFailure::Internal`] for a refused plan that reaches the renderer.
pub fn generate_validators(
    input: &GenerateInput<'_, ValidatorsOptions>,
) -> Result<Generated, TargetFailure> {
    if !input.artefacts.is_on(VALIDATORS_ARTEFACT) {
        return Ok(Generated::default());
    }

    let dto_refusals = refuse_dto_forms(input.ir);
    let layout = match plan_validators_layout(input.ir) {
        Ok(layout) => layout,
        Err(TargetFailure::Refused(Refused(layout_refusals))) => {
            return Err(refused_without_repeats(layout_refusals, dto_refusals));
        }
        Err(failure) => return Err(failure),
    };
    let collected = plan_validators_collecting_refusals(input.ir, layout)?;

    if !collected.refusals.is_empty() || !dto_refusals.is_empty() {
        return Err(refused_without_repeats(collected.refusals, dto_refusals));
    }

    let plan = collected.plan;
    let rules = input.options.rules;
    let mut modules: Vec<PlannedModule> = Vec::new();

    for direction in DIRECTIONS {
        let dtos = dto_module_source(
            direction,
            plan.schema_modules.in_direction(direction),
            rules,
        )?;

        modules.push(PlannedModule {
            module: dto_module(direction),
            source: dtos.source,
            library_imports: dtos.library_imports,
        });
        modules.push(PlannedModule {
            module: schema_module(direction),
            source: schema_module_source(direction, plan.schema_modules.in_direction(direction))?,
            library_imports: String::new(),
        });
    }

    let operation_inputs = operation_input_module_source(&plan.operation_inputs, rules)?;

    modules.push(PlannedModule {
        module: OPERATION_INPUT_MODULE,
        source: operation_inputs.source,
        library_imports: operation_inputs.library_imports,
    });

    let mut files: Vec<GeneratedFile> = Vec::new();

    for PlannedModule {
        module,
        source,
        library_imports,
    } in &modules
    {
        let Some(contents) = module_contents(
            module,
            source,
            library_imports,
            ImportSpecifierStyle::default(),
        ) else {
            continue;
        };

        files.push(GeneratedFile {
            path: module_path(module),
            contents,
        });
    }

    if files.is_empty() {
        return Ok(Generated::default());
    }

    let index = index_file(&files);

    files.extend(validator_runtime_files());
    files.push(GeneratedFile {
        path: module_path(WIRE_CHECKS_MODULE),
        contents: WIRE_CHECKS_SOURCE.to_owned(),
    });
    files.push(index);

    Ok(Generated {
        files,
        warnings: Vec::new(),
    })
}

fn refused_without_repeats(refusals: Vec<Refusal>, dto_refusals: Vec<Refusal>) -> TargetFailure {
    let mut all = refusals;

    all.extend(dto_refusals);

    Refused(without_repeats(all)).into()
}

/// The api index: each DTO and schema module under its direction's namespace, the operation input
/// flat.
fn index_file(files: &[GeneratedFile]) -> GeneratedFile {
    let written = |module: &str| files.iter().any(|file| file.path == module_path(module));
    let mut modules: Vec<IndexedModule> = Vec::new();

    for direction in DIRECTIONS {
        for (module, namespace) in [
            (dto_module(direction), dto_namespace(direction)),
            (schema_module(direction), schema_namespace(direction)),
        ] {
            if written(module) {
                modules.push(IndexedModule::Whole {
                    module: module.to_owned(),
                    namespace: Some(namespace.to_owned()),
                });
            }
        }
    }

    if written(OPERATION_INPUT_MODULE) {
        modules.push(IndexedModule::Whole {
            module: OPERATION_INPUT_MODULE.to_owned(),
            namespace: None,
        });
    }

    GeneratedFile {
        path: module_path(INDEX_MODULE),
        contents: api_index_source(&modules, ImportSpecifierStyle::default()),
    }
}
