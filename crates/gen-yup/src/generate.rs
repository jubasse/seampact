//! The files of the `yup` target: the schema validators of each direction, the operation input
//! validators and the generated checks and support they share, or every refusal at once: a form
//! the slice does not use is refused by name, never approximated (A47).

use indexmap::IndexSet;
use seampact_family_typescript::{module_path, module_specifier_literal};
use seampact_family_validators::{
    OPERATION_INPUT_MODULE, ValidatorsOptions, WIRE_CHECKS_MODULE, WIRE_CHECKS_SOURCE, index_file,
    module_contents, plan_validators_layout, schema_module,
};
use seampact_plan::SchemaDirection;
use seampact_plan::validators::plan_validators_within_wire_names;
use seampact_target::{
    GenerateInput, Generated, GeneratedFile, ImportSpecifierStyle, TargetFailure,
    relative_module_specifier,
};

use crate::layout::YUP_IMPORT;
use crate::module_rendering::YupModuleSource;
use crate::operation_input::operation_input_module_source;
use crate::path_keys::YUP_WIRE_NAME_LIMIT;
use crate::schema_module::schema_module_source;
use crate::target::VALIDATORS_ARTEFACT;
use crate::yup_support::{YUP_SUPPORT_MODULE, YUP_SUPPORT_SOURCE};

/// A module and what it declares.
struct RenderedModule {
    module: &'static str,
    source: YupModuleSource,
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
    let plan = plan_validators_within_wire_names(input.ir, layout, &YUP_WIRE_NAME_LIMIT)?;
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
        let imports = library_imports(module, &source.support_names, input.import_specifiers);
        let Some(contents) =
            module_contents(module, &source.source, &imports, input.import_specifiers)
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
        .any(|written| !written.source.source.wire_checks.is_empty())
    {
        files.push(GeneratedFile {
            path: module_path(WIRE_CHECKS_MODULE),
            contents: WIRE_CHECKS_SOURCE.to_owned(),
        });
    }

    if modules
        .iter()
        .any(|written| !written.source.support_names.is_empty())
    {
        files.push(GeneratedFile {
            path: module_path(YUP_SUPPORT_MODULE),
            contents: YUP_SUPPORT_SOURCE.to_owned(),
        });
    }

    let index = index_file(&files, input.import_specifiers);

    files.extend(index);

    Ok(Generated {
        files,
        warnings: Vec::new(),
    })
}

/// The yup import of a module, then the import of the support names it uses.
fn library_imports(
    module: &str,
    support_names: &IndexSet<&'static str>,
    style: ImportSpecifierStyle,
) -> String {
    if support_names.is_empty() {
        return YUP_IMPORT.to_owned();
    }

    let specifier = relative_module_specifier(&module_path(module), YUP_SUPPORT_MODULE, style);
    let mut names: Vec<&str> = support_names.iter().copied().collect();

    names.sort_unstable();

    format!(
        "{YUP_IMPORT}\nimport {{ {} }} from {};",
        names.join(", "),
        module_specifier_literal(&specifier)
    )
}
