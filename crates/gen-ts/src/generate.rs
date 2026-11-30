//! The files of the `ts` target: the schemas module, the three operation modules, the api
//! constants and the index, or every refusal at once: a form the slice does not use is refused by
//! name, never approximated (A47).

use seampact_family_typescript::{IndexedModule, api_index_source};
use seampact_ir::{ContractIr, Operation, OutputEnumForm};
use seampact_target::{
    GenerateInput, Generated, GeneratedFile, ImportSpecifierStyle, IrLocation, NoOptions,
    NotGeneratedForm, Refusal, Refused, TargetFailure, refuse_not_generated_yet,
    refuse_unknown_value_at,
};

use crate::api_constants::api_constants_source;
use crate::layout::{
    API_CONSTANTS_MODULE, INDEX_MODULE, MODULE_EXTENSION, OPERATION_ERRORS_MODULE,
    OPERATION_INPUT_MODULE, OPERATION_OUTPUT_MODULE, SCHEMAS_MODULE, SCHEMAS_NAMESPACE,
    TypesLayout, plan_types_layout,
};
use crate::module_context::operation_module_context;
use crate::operation_errors::operation_errors_declaration;
use crate::operation_input::operation_input_declaration;
use crate::operation_output::operation_output_declaration;
use crate::schemas_module::schemas_module_source;
use crate::target::TYPES_ARTEFACT;
use crate::type_expression::{NamedTypeStyle, TypeContext};

type OperationDeclaration =
    fn(&Operation, &IrLocation, &mut TypeContext<'_>) -> Result<String, TargetFailure>;

/// A written module and its file, so the index names the module without reading its path back.
struct WrittenModule {
    module: &'static str,
    file: GeneratedFile,
}

struct OperationModule {
    module: &'static str,
    declaration: OperationDeclaration,
}

const OPERATION_MODULES: &[OperationModule] = &[
    OperationModule {
        module: OPERATION_INPUT_MODULE,
        declaration: operation_input_declaration,
    },
    OperationModule {
        module: OPERATION_OUTPUT_MODULE,
        declaration: operation_output_declaration,
    },
    OperationModule {
        module: OPERATION_ERRORS_MODULE,
        declaration: operation_errors_declaration,
    },
];

/// Writes the types of the api: the schemas module, the three operation modules, the api
/// constants and the index.
///
/// # Errors
///
/// Every refusal of the layout and of the forms the target cannot write, or
/// [`TargetFailure::Internal`] for a name the plan already refused.
pub fn generate_types(input: &GenerateInput<'_, NoOptions>) -> Result<Generated, TargetFailure> {
    if !input.artefacts.is_on(TYPES_ARTEFACT) {
        return Ok(Generated::default());
    }

    let ir = input.ir;
    let layout = plan_types_layout(ir)?;
    let mut refusals: Vec<Refusal> = Vec::new();

    refuse_api_forms(ir, &mut refusals);

    let mut modules: Vec<WrittenModule> = Vec::new();

    modules.extend(schemas_file(ir, &layout, &mut refusals)?);

    if !ir.operations.is_empty() {
        modules.extend(operation_files(
            ir,
            &layout,
            &mut refusals,
            input.import_specifiers,
        )?);
    }

    modules.extend(api_constants_file(ir, &mut refusals)?);

    if !refusals.is_empty() {
        return Err(Refused(refusals).into());
    }

    let index = index_file(&modules, input.import_specifiers);
    let mut files: Vec<GeneratedFile> = modules.into_iter().map(|written| written.file).collect();

    files.extend(index);

    Ok(Generated {
        files,
        warnings: Vec::new(),
    })
}

fn refuse_api_forms(ir: &ContractIr, refusals: &mut Vec<Refusal>) {
    let output_enums = &ir.api.wire.output_enums;
    let location = IrLocation::root().below(&["api", "wire", "outputEnums"]);

    match output_enums {
        OutputEnumForm::Open => refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::WireOutputEnumsOpen,
            "Open output enums",
            &location,
        )),
        OutputEnumForm::Unknown(value) => {
            refusals.push(refuse_unknown_value_at(&location, value.as_str()));
        }
        OutputEnumForm::Enum => {}
    }
}

/// The path of the file of `module`.
fn module_path(module: &str) -> String {
    format!("{module}{MODULE_EXTENSION}")
}

/// The file of `module`, its `source` ended by a newline.
fn module_file(module: &'static str, source: &str) -> WrittenModule {
    WrittenModule {
        module,
        file: GeneratedFile {
            path: module_path(module),
            contents: format!("{source}\n"),
        },
    }
}

fn schemas_file(
    ir: &ContractIr,
    layout: &TypesLayout,
    refusals: &mut Vec<Refusal>,
) -> Result<Option<WrittenModule>, TargetFailure> {
    let mut context = TypeContext::new(ir, layout, refusals, NamedTypeStyle::Bare);
    let source = schemas_module_source(&mut context)?;

    if source.is_empty() {
        return Ok(None);
    }

    Ok(Some(module_file(SCHEMAS_MODULE, &source)))
}

fn index_file(modules: &[WrittenModule], style: ImportSpecifierStyle) -> Option<GeneratedFile> {
    if modules.is_empty() {
        return None;
    }

    let indexed_modules: Vec<IndexedModule> = modules
        .iter()
        .map(|written| IndexedModule::Whole {
            module: written.module.to_owned(),
            namespace: (written.module == SCHEMAS_MODULE).then(|| SCHEMAS_NAMESPACE.to_owned()),
        })
        .collect();

    Some(GeneratedFile {
        path: module_path(INDEX_MODULE),
        contents: api_index_source(&indexed_modules, style),
    })
}

fn operation_files(
    ir: &ContractIr,
    layout: &TypesLayout,
    refusals: &mut Vec<Refusal>,
    style: ImportSpecifierStyle,
) -> Result<Vec<WrittenModule>, TargetFailure> {
    let mut files: Vec<WrittenModule> = Vec::new();

    for OperationModule {
        module,
        declaration,
    } in OPERATION_MODULES
    {
        let mut module_context = operation_module_context(ir, layout, &mut *refusals, style);
        let mut declarations: Vec<String> = Vec::new();

        for (index, operation) in ir.operations.iter().enumerate() {
            let location = IrLocation::operation_location(index, operation.id.clone());

            declarations.push(declaration(
                operation,
                &location,
                &mut module_context.context,
            )?);
        }

        let mut parts = module_context.import_lines(module);

        parts.extend(declarations);

        files.push(module_file(module, &parts.join("\n\n")));
    }

    Ok(files)
}

fn api_constants_file(
    ir: &ContractIr,
    refusals: &mut Vec<Refusal>,
) -> Result<Option<WrittenModule>, TargetFailure> {
    if ir.operations.is_empty() && ir.errors.is_empty() {
        return Ok(None);
    }

    let source = api_constants_source(ir, refusals)?;

    Ok(Some(module_file(API_CONSTANTS_MODULE, &source)))
}
