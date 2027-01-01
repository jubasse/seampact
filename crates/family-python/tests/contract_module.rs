//! The contract module over the reference contracts, compared with the `contract.py` the 1.x
//! `FastAPI` generator wrote for them (the native oracle trees).

use std::fs;

use seampact_code_model::{PYTHON, print_source_file};
use seampact_family_python::{ContractModuleInput, api_names, contract_module};
use seampact_ir::ContractIr;
use seampact_plan::server_forms::Refusals;
use seampact_target::TargetId;
use seampact_target_testing::{
    TestResult, json_at_mut, operation_index, reference_ir, reference_ir_with,
};
use serde_json::json;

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

fn printed_contract(ir: &ContractIr) -> TestResult<String> {
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let names = api_names(ir, &mut refusals)?;
    let file = contract_module(
        &ContractModuleInput {
            ir,
            names: &names,
            mount: "",
            runtime_version: RECORDED_VERSION,
        },
        &mut refusals,
    )?;

    assert!(refusals.is_empty(), "{:?}", refusals.into_refusals());

    Ok(print_source_file(&file, &PYTHON))
}

fn assert_contract_matches(api: &str, oracle_case: &str) -> TestResult {
    let ir = reference_ir(api)?;
    let expected = fs::read_to_string(format!("{ORACLE}/{oracle_case}/generated/api/contract.py"))?;

    assert_eq!(
        printed_contract(&ir)?,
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

/// The contract module of `tasks` with `getTask`'s first field right in `direction`, its right open to guests when
/// `guest` holds a reason.
fn contract_with_field_right(guest: Option<&str>, direction: &str) -> TestResult<String> {
    let ir = reference_ir_with("tasks", |document| {
        if let Some(reason) = guest {
            json_at_mut(document, "/rights/tasks.seeEffort")?
                .as_object_mut()
                .ok_or("no right")?
                .insert("guest".to_owned(), json!(reason));
        }

        let index = operation_index(document, "getTask")?;

        *json_at_mut(
            document,
            &format!("/operations/{index}/fieldRights/0/direction"),
        )? = json!(direction);

        Ok(())
    })?;

    printed_contract(&ir)
}

#[test]
fn only_an_output_field_right_open_to_guests_is_marked_guest() -> TestResult {
    const MARK: &str = r#""guest": True"#;
    let reason = Some("Anyone may read the effort.");
    let output = contract_with_field_right(reason, "output")?
        .matches(MARK)
        .count();
    // The other operations keep their output rights: only the one turned to input loses its mark.
    let with_one_input = contract_with_field_right(reason, "input")?
        .matches(MARK)
        .count();

    assert_eq!(output, with_one_input + 1);
    assert!(!contract_with_field_right(None, "output")?.contains(r#""guest""#));

    Ok(())
}
