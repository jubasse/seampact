//! The skeleton the zod and yup targets share to write their files: the schema modules of each
//! direction, the operation input module, the generated checks, the library's support module and
//! the index, over the renderers the library's row names.

use indexmap::IndexSet;
use seampact_family_typescript::module_path;
use seampact_ir::ContractIr;
use seampact_plan::SchemaDirection;
use seampact_plan::validators::{OperationInputPlan, SchemaPlan, ValidatorsLayout, ValidatorsPlan};
use seampact_target::{
    GenerateInput, Generated, GeneratedFile, ImportSpecifierStyle, TargetFailure,
};

use crate::index_file::index_file;
use crate::layout::{
    OPERATION_INPUT_MODULE, WIRE_CHECKS_MODULE, plan_validators_layout, schema_module,
};
use crate::module_source::{ModuleSource, module_contents};
use crate::rules_option::ValidatorsOptions;
use crate::validators_library::VALIDATORS_ARTEFACT;
use crate::wire_checks::WIRE_CHECKS_SOURCE;
use seampact_plan::target_options::RulesMode;

/// A module's source and the names it takes from the library's support module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryModuleSource {
    /// The declarations, the generated checks and the namespaces the module imports.
    pub source: ModuleSource,
    /// The names the module imports from the support module; empty for a library with none.
    pub support_names: IndexSet<&'static str>,
}

impl LibraryModuleSource {
    /// A module source that imports nothing from a support module.
    #[must_use]
    pub fn without_support(source: ModuleSource) -> Self {
        Self {
            source,
            support_names: IndexSet::new(),
        }
    }
}

/// The module a library writes beside its validators when one of them imports from it.
#[derive(Debug, Clone, Copy)]
pub struct SupportModule {
    /// The module path, without extension.
    pub module: &'static str,
    /// The module's source.
    pub source: &'static str,
}

/// What a library renders with the shared skeleton, as data.
#[derive(Debug, Clone, Copy)]
pub struct ValidatorsRendering {
    /// Plans the validators of the api over `layout`, refusing what the library cannot write.
    pub plan: fn(&ContractIr, ValidatorsLayout) -> Result<ValidatorsPlan, TargetFailure>,
    /// The module source of the schema validators of one direction.
    pub schema_module_source:
        fn(&[SchemaPlan], RulesMode) -> Result<LibraryModuleSource, TargetFailure>,
    /// The module source of the operation input validators.
    pub operation_input_module_source:
        fn(&[OperationInputPlan], RulesMode) -> Result<LibraryModuleSource, TargetFailure>,
    /// The imports a module starts with: the library's, then those of the support names it uses.
    pub library_imports: fn(&str, &LibraryModuleSource, ImportSpecifierStyle) -> String,
    /// The support module, when the library has one.
    pub support: Option<SupportModule>,
}

/// A module and what it declares.
struct RenderedModule {
    module: &'static str,
    source: LibraryModuleSource,
}

/// Writes the validators of the api with the renderers of `rendering`, or nothing when the
/// artefact is off.
///
/// # Errors
///
/// Every refusal of the plan, or [`TargetFailure::Internal`] for a refused plan that reaches the
/// renderer.
pub fn generate_shared_validators(
    input: &GenerateInput<'_, ValidatorsOptions>,
    rendering: &ValidatorsRendering,
) -> Result<Generated, TargetFailure> {
    if !input.artefacts.is_on(VALIDATORS_ARTEFACT) {
        return Ok(Generated::default());
    }

    let layout = plan_validators_layout(input.ir)?;
    let plan = (rendering.plan)(input.ir, layout)?;
    let rules = input.options.rules;
    let modules = [
        RenderedModule {
            module: schema_module(SchemaDirection::Input),
            source: (rendering.schema_module_source)(&plan.schema_modules.input, rules)?,
        },
        RenderedModule {
            module: schema_module(SchemaDirection::Output),
            source: (rendering.schema_module_source)(&plan.schema_modules.output, rules)?,
        },
        RenderedModule {
            module: OPERATION_INPUT_MODULE,
            source: (rendering.operation_input_module_source)(&plan.operation_inputs, rules)?,
        },
    ];
    let mut files: Vec<GeneratedFile> = Vec::new();

    for RenderedModule { module, source } in &modules {
        let imports = (rendering.library_imports)(module, source, input.import_specifiers);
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

    if let Some(support) = rendering.support
        && modules
            .iter()
            .any(|written| !written.source.support_names.is_empty())
    {
        files.push(GeneratedFile {
            path: module_path(support.module),
            contents: support.source.to_owned(),
        });
    }

    let index = index_file(&files, input.import_specifiers);

    files.extend(index);

    Ok(Generated {
        files,
        warnings: Vec::new(),
    })
}
