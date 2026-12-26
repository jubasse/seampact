//! The contract module over the reference contracts, compared with the `contract.py` the 1.x
//! `FastAPI` generator wrote for them (the native oracle trees).

use std::fs;

use seampact_code_model::{PYTHON, print_source_file};
use seampact_family_python::{ContractModuleInput, api_names, contract_module};
use seampact_plan::server_forms::Refusals;
use seampact_target::TargetId;
use seampact_target_testing::{TestResult, reference_ir};

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/fastapi"
);
const GENERATED_HEADER_LINE: usize = 1;
/// The token the expected trees write in place of the version of the build.
const RECORDED_VERSION: &str = "<version>";

fn without_header(text: &str) -> String {
    let body: Vec<&str> = text.lines().skip(GENERATED_HEADER_LINE).collect();

    format!("{}\n", body.join("\n"))
}

fn assert_contract_matches(api: &str, oracle_case: &str) -> TestResult {
    let ir = reference_ir(api)?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let names = api_names(&ir, &mut refusals)?;
    let file = contract_module(
        &ContractModuleInput {
            ir: &ir,
            names: &names,
            mount: "",
            runtime_version: RECORDED_VERSION,
        },
        &mut refusals,
    )?;
    let expected = fs::read_to_string(format!("{ORACLE}/{oracle_case}/generated/api/contract.py"))?;

    assert!(refusals.is_empty(), "{:?}", refusals.into_refusals());
    assert_eq!(
        print_source_file(&file, &PYTHON),
        without_header(&expected),
        "contract of {api}"
    );

    Ok(())
}

#[test]
fn the_contract_of_the_tasks_api_is_the_one_x_module() -> TestResult {
    assert_contract_matches("tasks", "tasks")
}

#[test]
fn the_contract_of_an_api_with_headers_and_devices_is_the_one_x_module() -> TestResult {
    assert_contract_matches("tasksDevices", "tasks-devices")
}

#[test]
fn the_contract_of_an_api_with_writes_and_proofs_is_the_one_x_module() -> TestResult {
    assert_contract_matches("tasksServiceWrites", "tasks-service-writes")
}
