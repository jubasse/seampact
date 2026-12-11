//! The fastapi target's files for one api (`generator.py`): the schemas, the operation types, the
//! contract, the route helpers, the placement and the native docs.

use seampact_code_model::{Item, PYTHON, SourceFile, print_source_file};
use seampact_diagnostics::InternalError;
use seampact_family_python::{
    ContractModuleInput, FrameworkDocument, NAMES_REGISTERED, OperationTypesInput,
    PythonGenerateInput, RUNTIME_VERSION, api_layout, api_names, contract_module,
    deadline_additions, native_docs_file, operation_types_module, proof_models,
    pydantic_schemas_module, refuse_missing_matrix_row, refuse_unserved_forms,
    route_helpers_module, route_table, with_input_schemas,
};
use seampact_plan::server_forms::{Refusals, handler_form_warnings};
use seampact_target::{CompatibilityMatrix, Generated, GeneratedFile, Refused, TargetFailure};

use crate::options::read_options;
use crate::placement_module::{PlacementInput, placement_module};
use crate::target::{COMPATIBILITY_PACKAGE, FASTAPI_ID};

const FRAMEWORKS: &str = "FastAPI and Starlette";
const FASTAPI_DOCUMENT: FrameworkDocument<'static> = FrameworkDocument {
    target: "fastapi",
    framework: "FastAPI",
    owned_schemas: &["ValidationError", "HTTPValidationError"],
};

/// Writes the files of the entry, sorted by path.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with every refusal found, [`TargetFailure::Internal`] for a name
/// the generator cannot write.
pub(crate) fn generate_fastapi(
    input: &PythonGenerateInput<'_>,
) -> Result<Generated, TargetFailure> {
    let generate = input.input;
    let ir = generate.ir;
    let mut options_refusals = Refusals::new(FASTAPI_ID);
    let options = read_options(input, &mut options_refusals);
    let mut refusals = Refusals::new(FASTAPI_ID);
    let matrix = CompatibilityMatrix::parse()
        .map_err(|error| InternalError::new(format!("the compatibility matrix: {error}")))?;

    refuse_missing_matrix_row(COMPATIBILITY_PACKAGE, &matrix, FRAMEWORKS, &mut refusals);
    refuse_unserved_forms(ir, &mut refusals);

    let layout = api_layout(ir, &input.kept.plan, &mut refusals)?;
    let with_inputs = with_input_schemas(ir, &layout);
    let names = api_names(&with_inputs, &mut refusals)?;
    let routes = route_table(ir, generate.mount, &mut refusals)?;
    let schemas = pydantic_schemas_module(&with_inputs, &names, options.rules, &mut refusals)?;
    let request_additions = deadline_additions(ir, &layout, &mut refusals)?;
    let operations = operation_types_module(
        &OperationTypesInput {
            ir: &with_inputs,
            names: &names,
            layout: &layout,
            request_additions: &request_additions,
        },
        &mut refusals,
    )?;
    let contract = contract_module(
        &ContractModuleInput {
            ir,
            names: &names,
            mount: generate.mount,
            runtime_version: RUNTIME_VERSION,
        },
        &mut refusals,
    )?;
    let proofs = proof_models(&layout, &names);
    let placement = placement_module(&PlacementInput {
        ir,
        layout: &layout,
        proof_models: &proofs,
        routes: &routes,
        options: &options,
        generate,
        matrix: &matrix,
    })?;
    let mut files = vec![
        printed("schemas.py", &schemas),
        printed("__init__.py", &package_module(ir.api.id.as_str())),
        printed("operations.py", &operations),
        printed("contract.py", &contract),
        printed("fastapi.py", &placement),
    ];

    if options.switches.route_helpers {
        let helpers = route_helpers_module(ir, &routes, NAMES_REGISTERED, &mut refusals)?;

        files.push(printed("routes.py", &helpers));
    }

    if options.switches.native_docs {
        let kept: Vec<&str> = layout.operations.keys().map(String::as_str).collect();

        files.extend(native_docs_file(
            generate.native_docs_document,
            &kept,
            &FASTAPI_DOCUMENT,
            &mut refusals,
        ));
    }

    let mut found = options_refusals.into_refusals();

    found.extend(input.kept.refusals.iter().cloned());
    found.extend(refusals.into_refusals());

    if !found.is_empty() {
        return Err(Refused(found).into());
    }

    files.sort_by(|left, right| left.path.cmp(&right.path));

    Ok(Generated {
        files,
        warnings: handler_form_warnings(ir),
    })
}

fn package_module(api: &str) -> SourceFile {
    SourceFile {
        namespace: None,
        doc: vec![format!(
            "The generated code of api '{api}' for the FastAPI target."
        )],
        import_groups: Vec::new(),
        items: Vec::<Item>::new(),
    }
}

fn printed(path: &str, file: &SourceFile) -> GeneratedFile {
    GeneratedFile {
        path: path.to_owned(),
        contents: print_source_file(file, &PYTHON),
    }
}
