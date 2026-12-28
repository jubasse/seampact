//! The contract class and the route helpers over the reference contracts, compared with the PHP
//! files the 1.x Laravel generator wrote for them (the native oracle trees).

use std::fs;

use seampact_code_model::{
    ApiLayout, BoundaryNames, ContractClassInput, PHP, PHP_LARAVEL, PHP_TYPES, RouteHelpersInput,
    claim_route_helper_classes, contract_class_declaration, identifier_of, print_source_file,
    route_helper_declarations,
};
use seampact_ir::ContractIr;
use seampact_naming::Role;
use seampact_plan::server_forms::{KeptForms, KeptFormsRequest, Refusals, plan_kept_forms};
use seampact_target::{FrameworkRouteScope, GENERATOR_VERSION, TargetId};
use seampact_target_testing::{TestResult, reference_ir};

const NAMESPACE: &str = "App\\Generated\\Api";
const LARAVEL_NAMESPACE: &str = "App\\Generated\\Api\\Laravel";
const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/laravel"
);
const GENERATED_HEADER_LINE: usize = 1;
// The expected trees write the version of the build as a token.
const RECORDED_VERSION: &str = "'<version>'";
const TARGET: TargetId = TargetId::new("laravel");

struct Api {
    ir: ContractIr,
    kept: KeptForms,
    layout: ApiLayout,
}

fn api(case: &str, contract: &str) -> TestResult<Api> {
    let ir = reference_ir(contract)?;
    let kept = plan_kept_forms(
        &ir,
        &KeptFormsRequest {
            target: TARGET,
            releases: &[],
        },
    )?
    .plan;
    let mut refusals = Refusals::new(TARGET);
    let mut layout = ApiLayout::new(&ir, &PHP, NAMESPACE, &kept, &mut refusals)?;

    layout.claim_identities(&ir, &kept, LARAVEL_NAMESPACE, &mut refusals)?;

    assert!(refusals.into_refusals().is_empty(), "{case}");

    Ok(Api { ir, kept, layout })
}

// The expected file without the header the writer adds under `<?php`, the blank line before it, and
// with the version token replaced by the version of this build.
fn oracle(case: &str, file: &str) -> TestResult<String> {
    let text = fs::read_to_string(format!("{ORACLE}/{case}/app/Generated/Api/{file}"))?.replacen(
        "<?php\n\n",
        "<?php\n",
        1,
    );

    Ok(text
        .split_inclusive('\n')
        .enumerate()
        .filter(|(index, _)| *index != GENERATED_HEADER_LINE)
        .map(|(_, line)| line)
        .collect::<String>()
        .replace(RECORDED_VERSION, &format!("'{GENERATOR_VERSION}'")))
}

fn boundary_names(api: &Api, api_type: &str) -> TestResult<BoundaryNames> {
    let mut operation_classes = indexmap::IndexMap::new();

    for kept in &api.kept.operations {
        let operation = api
            .ir
            .operations
            .get(kept.index)
            .ok_or("a kept operation is not in the IR")?;
        let mut segments = operation.name.segments.clone();

        segments.push("request".to_owned());

        operation_classes.insert(
            kept.operation_id.clone(),
            vec![(
                "request".to_owned(),
                format!(
                    "{NAMESPACE}\\{}",
                    identifier_of(&PHP, &segments, Role::Schema, None)?
                ),
            )],
        );
    }

    Ok(BoundaryNames {
        contract_class: format!("{LARAVEL_NAMESPACE}\\{api_type}Contract"),
        routes_class: format!("{LARAVEL_NAMESPACE}\\{api_type}Routes"),
        unexpected_error_listener: format!("{LARAVEL_NAMESPACE}\\UnexpectedErrorListener"),
        input_rules: Some(format!("{LARAVEL_NAMESPACE}\\{api_type}InputRules")),
        operation_classes,
    })
}

fn assert_contract_class(case: &str, contract: &str, api_type: &str) -> TestResult {
    let api = api(case, contract)?;
    let names = boundary_names(&api, api_type)?;
    let (file, declaration) = contract_class_declaration(&ContractClassInput {
        ir: &api.ir,
        kept: &api.kept,
        layout: &api.layout,
        names: &names,
        framework_routes: &[],
        framework_route_scope: FrameworkRouteScope::Contract,
        mount: "",
    })?;
    let printed = print_source_file(&file.source_file(declaration), &PHP_LARAVEL);

    assert_eq!(
        printed,
        oracle(case, &format!("Laravel/{api_type}Contract.php"))?,
        "{case}"
    );

    Ok(())
}

#[test]
fn the_contract_class_prints_as_the_one_x_file() -> TestResult {
    assert_contract_class("tasks", "tasks", "Tasks")
}

#[test]
fn the_contract_class_lists_the_response_headers_of_an_operation() -> TestResult {
    assert_contract_class("tasks-responses", "tasksResponses", "TasksResponses")
}

#[test]
fn the_route_names_and_the_url_builders_print_as_the_one_x_files() -> TestResult {
    let mut api = api("tasks", "tasks")?;
    let mut refusals = Refusals::new(TARGET);
    let classes = claim_route_helper_classes(
        &mut api.layout,
        &format!("{LARAVEL_NAMESPACE}\\TasksContract"),
        &mut refusals,
    );
    let declarations = route_helper_declarations(
        &classes,
        &RouteHelpersInput {
            ir: &api.ir,
            kept: &api.kept,
            layout: &api.layout,
            types: &PHP_TYPES,
            mount: "",
            wire_values_class: "Seampact\\Codegen\\Runtime\\WireValues",
        },
        &mut refusals,
    )?;

    assert_eq!(refusals.into_refusals(), Vec::new());

    let printed: Vec<String> = declarations
        .into_iter()
        .map(|(file, declaration)| print_source_file(&file.source_file(declaration), &PHP_LARAVEL))
        .collect();

    assert_eq!(printed[0], oracle("tasks", "Laravel/TasksRouteNames.php")?);
    assert_eq!(printed[1], oracle("tasks", "Laravel/TasksUrls.php")?);

    Ok(())
}
