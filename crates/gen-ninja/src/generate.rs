//! The ninja target's files for one api (`generator.py`): the schemas, the operation types, the
//! contract, the route helpers, the Django boundary, the placement and the native docs.

use indexmap::IndexMap;
use seampact_code_model::{PYTHON, SourceFile, identifier_of};
use seampact_diagnostics::InternalError;
use seampact_family_django::{
    BoundaryBase, BoundaryInput, ModelFramework, boundary_module, contract_paths,
    routes_named_by_path,
};
use seampact_family_python::{
    ContractModuleInput, FrameworkDocument, NAMES_REGISTERED_UNDER_NAMESPACE, OperationTypesInput,
    PYDANTIC_MAJOR, PYDANTIC_PACKAGE, PythonGenerateInput, api_layout, api_names, contract_module,
    deadline_additions, native_docs_file, operation_types_module, package_module, printed_module,
    proof_models, pydantic_schemas_module, refuse_missing_matrix_row, refuse_unserved_forms,
    route_helpers_module, route_table, with_input_schemas,
};
use seampact_ir::ContractIr;
use seampact_naming::Role;
use seampact_plan::server_forms::{Refusals, handler_form_warnings};
use seampact_target::{
    CompatibilityMatrix, FrameworkRouteCheck, GENERATOR_VERSION, Generated, Refused, TargetFailure,
};

use crate::options::{NinjaOptions, read_options};
use crate::placement_module::{PlacementInput, placement_module};
use crate::target::{COMPATIBILITY_PACKAGE, NINJA_ID};

const FRAMEWORKS: &str = "Django and Django Ninja";
const PACKAGE_TARGET_TITLE: &str = "Ninja";
const NINJA_DOCUMENT: FrameworkDocument<'static> = FrameworkDocument {
    target: "ninja",
    framework: "Django Ninja",
    owned_schemas: &[],
};
const BOUNDARY_BASE: BoundaryBase = BoundaryBase {
    module: "seampact.ninja.runtime",
    alias: "_ninja_runtime",
    name: "NinjaContractBoundary",
};

/// Writes the files of the entry, sorted by path.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with every refusal found, [`TargetFailure::Internal`] for a name
/// the generator cannot write.
pub(crate) fn generate_ninja(input: &PythonGenerateInput<'_>) -> Result<Generated, TargetFailure> {
    let generate = input.input;
    let ir = generate.ir;
    let mut options_refusals = Refusals::new(NINJA_ID);
    let options = read_options(input, &mut options_refusals);
    let mut refusals = Refusals::new(NINJA_ID);
    let matrix = CompatibilityMatrix::parse()
        .map_err(|error| InternalError::new(format!("the compatibility matrix: {error}")))?;

    refuse_missing_matrix_row(COMPATIBILITY_PACKAGE, &matrix, FRAMEWORKS, &mut refusals);
    refuse_unserved_forms(ir, &mut refusals);

    let layout = api_layout(ir, &input.kept.plan, &mut refusals)?;
    let with_inputs = with_input_schemas(ir, &layout);
    let names = api_names(&with_inputs, &mut refusals)?;
    let operation_order: Vec<&str> = ir
        .operations
        .iter()
        .map(|operation| operation.id.as_str())
        .collect();
    let paths = contract_paths(
        &route_table(ir, generate.mount, &mut refusals)?,
        &operation_order,
    )?;
    let routes = routes_named_by_path(&paths);
    let api_class = identifier_of(&PYTHON, &ir.api.name.segments, Role::Schema, None)?;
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
            runtime_version: GENERATOR_VERSION,
        },
        &mut refusals,
    )?;
    let boundary = boundary_file(
        ir,
        &api_class,
        &options,
        &matrix,
        generate.framework_routes,
        generate.allow_untested,
    );
    let proofs = proof_models(&layout, &names);
    let placement = placement_module(&PlacementInput {
        ir,
        layout: &layout,
        proof_models: &proofs,
        routes: &routes,
        mount: generate.mount,
        options: &options,
    })?;
    let mut files = vec![
        printed_module(
            "__init__.py",
            &package_module(ir.api.id.as_str(), PACKAGE_TARGET_TITLE),
        ),
        printed_module("schemas.py", &schemas),
        printed_module("operations.py", &operations),
        printed_module("contract.py", &contract),
        printed_module("django.py", &boundary),
        printed_module("ninja.py", &placement),
    ];

    if options.shared.route_helpers {
        let helpers =
            route_helpers_module(ir, &routes, NAMES_REGISTERED_UNDER_NAMESPACE, &mut refusals)?;

        files.push(printed_module("routes.py", &helpers));
    }

    if options.native_docs {
        let kept: Vec<&str> = layout.operations.keys().map(String::as_str).collect();

        files.extend(native_docs_file(
            generate.native_docs_document,
            &kept,
            &NINJA_DOCUMENT,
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

fn boundary_file(
    ir: &ContractIr,
    api_class: &str,
    options: &NinjaOptions,
    matrix: &CompatibilityMatrix,
    framework_routes: &FrameworkRouteCheck,
    allow_untested: &[String],
) -> SourceFile {
    boundary_module(&BoundaryInput {
        api: ir.api.id.as_str(),
        api_class,
        generated_by: GENERATOR_VERSION,
        handler_resources: &IndexMap::new(),
        run_time_options: &options.shared.run_time_options(),
        matrix: matrix
            .python_targets
            .iter()
            .find(|row| row.package == COMPATIBILITY_PACKAGE),
        allow_untested,
        framework_routes: framework_routes.allowed_routes(),
        base: BOUNDARY_BASE,
        settings_module: None,
        model_framework: Some(ModelFramework {
            package: PYDANTIC_PACKAGE,
            major: PYDANTIC_MAJOR,
        }),
    })
}
