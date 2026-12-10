//! The operations module over the reference contracts, compared with the `operations.py` the 1.x
//! `FastAPI` generator wrote for them (the native oracle trees).

use std::fs;

use indexmap::IndexMap;
use seampact_code_model::{PYTHON, print_source_file};
use seampact_family_python::{
    OperationTypesInput, api_layout, api_names, operation_types_module, with_input_schemas,
};
use seampact_plan::server_forms::{KeptFormsRequest, Refusals, plan_kept_forms};
use seampact_target::TargetId;
use seampact_target_testing::{TestResult, reference_ir};

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/fastapi"
);
const GENERATED_HEADER_LINE: usize = 1;

fn assert_operations_match(api: &str, oracle_case: &str) -> TestResult {
    let ir = reference_ir(api)?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let kept = plan_kept_forms(
        &ir,
        &KeptFormsRequest {
            target: TargetId::new("fastapi"),
            releases: &[],
        },
    )?
    .plan;
    let layout = api_layout(&ir, &kept, &mut refusals)?;
    let ir = with_input_schemas(&ir, &layout);
    let names = api_names(&ir, &mut refusals)?;
    let file = operation_types_module(
        &OperationTypesInput {
            ir: &ir,
            names: &names,
            layout: &layout,
            request_additions: &IndexMap::new(),
        },
        &mut refusals,
    )?;
    let expected = fs::read_to_string(format!(
        "{ORACLE}/{oracle_case}/generated/api/operations.py"
    ))?;
    let body: Vec<&str> = expected.lines().skip(GENERATED_HEADER_LINE).collect();

    assert!(refusals.is_empty(), "{:?}", refusals.into_refusals());
    assert_eq!(
        print_source_file(&file, &PYTHON),
        format!("{}\n", body.join("\n")),
        "operations of {api}"
    );

    Ok(())
}

#[test]
fn the_operations_of_an_api_with_headers_and_devices_are_the_one_x_module() -> TestResult {
    assert_operations_match("tasksDevices", "tasks-devices")
}

#[test]
fn the_operations_of_the_tasks_api_are_the_one_x_module() -> TestResult {
    assert_operations_match("tasks", "tasks")
}
