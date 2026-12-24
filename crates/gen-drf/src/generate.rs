//! The drf target's files for one api (`generator.py`): the schemas, the operation types, the
//! contract, the `URLconf`, the typed settings, the Django boundary, the placement and the route
//! helpers.

use std::collections::HashMap;

use indexmap::IndexMap;
use seampact_code_model::{Expression, SourceFile};
use seampact_diagnostics::InternalError;
use seampact_family_django::{
    BoundaryBase, BoundaryInput, SETTINGS_MODULE, SettingsKey, boundary_module, contract_paths,
    routes_named_by_path, settings_module, urls_module,
};
use seampact_family_python::{
    ContractModuleInput, NAMES_REGISTERED, PythonGenerateInput, api_names, contract_module,
    module_import, package_module, printed_module, refuse_missing_matrix_row, route_helpers_module,
    route_table,
};
use seampact_ir::{ContractIr, InputMediaType as IrInputMediaType};
use seampact_plan::server_forms::{
    Delivery, Refusals, handler_form_warnings, refuse_restricted_sort_keys,
};
use seampact_target::{
    CompatibilityMatrix, FrameworkRouteCheck, GENERATOR_VERSION, Generated, IrLocation, Refused,
    TargetFailure,
};

use crate::api_layout::{DrfLayout, api_layout};
use crate::dataclass_schemas::dataclass_schemas_module;
use crate::drf_module::{DrfModuleInput, drf_module, view_class};
use crate::operation_types::operations_module;
use crate::options::{DrfOptions, read_options};
use crate::target::{COMPATIBILITY_PACKAGE, DRF_ID};

const FRAMEWORKS: &str = "Django and DRF";
const TARGET_TITLE: &str = "DRF";
const BOUNDARY_BASE: BoundaryBase = BoundaryBase {
    module: "seampact.drf.runtime",
    alias: "_drf_runtime",
    name: "DrfContractBoundary",
};

// DRF's own names for the classes an app sets per access kind.
const ACCESS_KEY_NAME: &str = "access";
const ACCESS_KEY_ANNOTATION: &str = "_abc.Mapping[str, _abc.Mapping[str, _abc.Sequence[str]]]";
// The dotted path of the serializer of each operation's input part, which the app's input rules
// extend; the key exists only when the entry turns `inputRules` on.
const INPUT_RULES_KEY_NAME: &str = "input_rules";
const INPUT_RULES_KEY_ANNOTATION: &str = "_abc.Mapping[str, _abc.Mapping[str, str]]";
const DRF_MODULE_PATH: &str = ".drf";
const DRF_MODULE_ALIAS: &str = "_drf";

/// The keys of `settings.SEAMPACT["<api>"]` DRF adds to the shared ones.
fn target_settings_keys(options: &DrfOptions) -> Vec<SettingsKey> {
    let mut keys = vec![SettingsKey::new(ACCESS_KEY_NAME, ACCESS_KEY_ANNOTATION)];

    if options.input_rules {
        keys.push(SettingsKey::new(
            INPUT_RULES_KEY_NAME,
            INPUT_RULES_KEY_ANNOTATION,
        ));
    }

    keys
}

/// Writes the files of the entry, sorted by path.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with every refusal found, [`TargetFailure::Internal`] for a name
/// the generator cannot write.
pub(crate) fn generate_drf(input: &PythonGenerateInput<'_>) -> Result<Generated, TargetFailure> {
    let generate = input.input;
    let ir = generate.ir;
    let mut options_refusals = Refusals::new(DRF_ID);
    let options = read_options(input, &mut options_refusals);
    let mut refusals = Refusals::new(DRF_ID);
    let matrix = CompatibilityMatrix::parse()
        .map_err(|error| InternalError::new(format!("the compatibility matrix: {error}")))?;

    refuse_missing_matrix_row(COMPATIBILITY_PACKAGE, &matrix, FRAMEWORKS, &mut refusals);

    let names = api_names(ir, &mut refusals)?;
    let layout = api_layout(ir, &input.kept.plan, &mut refusals)?;
    let routes = route_table(ir, generate.mount, &mut refusals)?;
    let operation_order: Vec<&str> = ir
        .operations
        .iter()
        .map(|operation| operation.id.as_str())
        .collect();
    let paths = contract_paths(&routes, &operation_order)?;

    refuse_input_media(ir, &mut refusals);
    refuse_restricted_sort_keys_of(ir, &mut refusals);

    let resources: Vec<String> = layout
        .owners
        .values()
        .map(|owner| owner.key.clone())
        .collect();
    let schemas = dataclass_schemas_module(ir, &names, &mut refusals)?;
    let operations = operations_module(ir, &names, &layout, &mut refusals)?;
    let contract = contract_module(
        &ContractModuleInput {
            ir,
            names: &names,
            mount: generate.mount,
            runtime_version: GENERATOR_VERSION,
        },
        &mut refusals,
    )?;
    let views = view_names(ir, &paths)?;
    let urls = urls_module(ir.api.id.as_str(), &paths, |contract_path, imports| {
        imports.push(module_import(DRF_MODULE_PATH, DRF_MODULE_ALIAS));

        view_expression(&views, contract_path.first().operation_id.as_str())
    });
    let settings = settings_module(
        ir.api.id.as_str(),
        &layout.api_class,
        &resources,
        &target_settings_keys(&options),
    );
    let boundary = boundary_file(
        ir,
        &layout,
        &options,
        &matrix,
        generate.framework_routes,
        generate.allow_untested,
    );
    let placement = drf_module(
        &DrfModuleInput {
            ir,
            names: &names,
            layout: &layout,
            paths: &paths,
            rules: options.rules,
        },
        &mut refusals,
    )?;
    let mut files = vec![
        printed_module(
            "__init__.py",
            &package_module(ir.api.id.as_str(), TARGET_TITLE),
        ),
        printed_module("schemas.py", &schemas),
        printed_module("operations.py", &operations),
        printed_module("contract.py", &contract),
        printed_module("urls.py", &urls),
        printed_module("settings.py", &settings),
        printed_module("django.py", &boundary),
        printed_module("drf.py", &placement),
    ];

    if options.shared.route_helpers {
        let helpers = route_helpers_module(
            ir,
            &routes_named_by_path(&paths),
            NAMES_REGISTERED,
            &mut refusals,
        )?;

        files.push(printed_module("routes.py", &helpers));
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
    layout: &DrfLayout,
    options: &DrfOptions,
    matrix: &CompatibilityMatrix,
    framework_routes: &FrameworkRouteCheck,
    allow_untested: &[String],
) -> SourceFile {
    let handler_resources = operations_by_resource(layout);

    boundary_module(&BoundaryInput {
        api: ir.api.id.as_str(),
        api_class: &layout.api_class,
        generated_by: GENERATOR_VERSION,
        handler_resources: &handler_resources,
        run_time_options: &options.shared.run_time_options(),
        matrix: matrix
            .python_targets
            .iter()
            .find(|row| row.package == COMPATIBILITY_PACKAGE),
        allow_untested,
        framework_routes: framework_routes.allowed_routes(),
        base: BOUNDARY_BASE,
        settings_module: Some(SETTINGS_MODULE),
        model_framework: None,
    })
}

// Each handler resource's settings key and the operations its handlers serve, in operation
// order.
fn operations_by_resource(layout: &DrfLayout) -> IndexMap<String, Vec<String>> {
    let mut operations: IndexMap<String, Vec<String>> = layout
        .owners
        .values()
        .map(|owner| (owner.key.clone(), Vec::new()))
        .collect();

    for (operation_id, names) in &layout.operations {
        if let Some(served) = operations.get_mut(&names.owner.key) {
            served.push(operation_id.clone());
        }
    }

    operations
}

// The view class of each path's first operation, by operation id.
fn view_names(
    ir: &ContractIr,
    paths: &[seampact_family_django::ContractPath],
) -> Result<HashMap<String, String>, TargetFailure> {
    let mut views = HashMap::new();

    for contract_path in paths {
        let operation_id = contract_path.first().operation_id.as_str();
        let first = ir
            .operations
            .iter()
            .find(|operation| operation.id.as_str() == operation_id)
            .ok_or_else(|| {
                InternalError::new(format!("the IR holds no operation '{operation_id}'"))
            })?;

        views.insert(operation_id.to_owned(), view_class(first)?);
    }

    Ok(views)
}

fn view_expression(views: &HashMap<String, String>, operation_id: &str) -> Expression {
    let view = views.get(operation_id).map_or("", String::as_str);

    Expression::Call {
        callee: Box::new(Expression::Name(format!(
            "{DRF_MODULE_ALIAS}.{view}.as_view"
        ))),
        arguments: Vec::new(),
    }
}

fn refuse_input_media(ir: &ContractIr, refusals: &mut Refusals) {
    for (index, operation) in ir.operations.iter().enumerate() {
        let Some(input) = &operation.input else {
            continue;
        };
        let at =
            IrLocation::operation_location(index, operation.id.clone()).below(&["input", "media"]);

        match &input.media {
            IrInputMediaType::ApplicationJson => {}
            IrInputMediaType::Unknown(unknown) => {
                refusals.unknown_value(&at, unknown.as_str());
            }
            IrInputMediaType::ApplicationXWwwFormUrlencoded
            | IrInputMediaType::MultipartFormData => {
                refusals.waiting(
                    "input.media",
                    &format!("A '{}' request body", input.media.as_str()),
                    &at,
                    Delivery::Consumer,
                );
            }
        }
    }
}

fn refuse_restricted_sort_keys_of(ir: &ContractIr, refusals: &mut Refusals) {
    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());

        refuse_restricted_sort_keys(operation, &at, refusals);
    }
}
