//! The files of the `zod` target: the schema validators of each direction, the operation input
//! validators and the generated checks they share, or every refusal at once: a form the slice
//! does not use is refused by name, never approximated (A47).

use seampact_family_typescript::module_path;
use seampact_family_validators::{
    ModuleSource, OPERATION_INPUT_MODULE, ValidatorsOptions, WIRE_CHECKS_MODULE,
    WIRE_CHECKS_SOURCE, index_file, module_contents, plan_validators_layout, schema_module,
};
use seampact_plan::SchemaDirection;
use seampact_plan::validators::plan_validators;
use seampact_target::{GenerateInput, Generated, GeneratedFile, TargetFailure};

use crate::layout::ZOD_IMPORT;
use crate::operation_input::operation_input_module_source;
use crate::schema_module::schema_module_source;
use crate::target::VALIDATORS_ARTEFACT;

/// A module and what it declares.
struct RenderedModule {
    module: &'static str,
    source: ModuleSource,
}

/// Writes the validators of the api, or nothing when the artefact is off.
///
/// # Errors
///
/// Every refusal of the plan, or [`TargetFailure::Internal`] for a refused plan that reaches the
/// renderer.
pub fn generate_validators(
    input: &GenerateInput<'_, ValidatorsOptions>,
) -> Result<Generated, TargetFailure> {
    if !input.artefacts.is_on(VALIDATORS_ARTEFACT) {
        return Ok(Generated::default());
    }

    let layout = plan_validators_layout(input.ir)?;
    let plan = plan_validators(input.ir, layout)?;
    let rules = input.options.rules;
    let modules = [
        RenderedModule {
            module: schema_module(SchemaDirection::Input),
            source: schema_module_source(&plan.schema_modules.input, rules)?,
        },
        RenderedModule {
            module: schema_module(SchemaDirection::Output),
            source: schema_module_source(&plan.schema_modules.output, rules)?,
        },
        RenderedModule {
            module: OPERATION_INPUT_MODULE,
            source: operation_input_module_source(&plan.operation_inputs, rules)?,
        },
    ];

    let mut files: Vec<GeneratedFile> = Vec::new();

    for RenderedModule { module, source } in &modules {
        let Some(contents) = module_contents(module, source, ZOD_IMPORT, input.import_specifiers)
        else {
            continue;
        };

        files.push(GeneratedFile {
            path: module_path(module),
            contents,
        });
    }

    if modules
        .iter()
        .any(|written| !written.source.wire_checks.is_empty())
    {
        files.push(GeneratedFile {
            path: module_path(WIRE_CHECKS_MODULE),
            contents: WIRE_CHECKS_SOURCE.to_owned(),
        });
    }

    let index = index_file(&files, input.import_specifiers);

    files.extend(index);

    Ok(Generated {
        files,
        warnings: Vec::new(),
    })
}
