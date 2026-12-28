//! The route table over the reference contracts, compared with the `routes=(...)` the 1.x
//! `FastAPI` placement wrote for them.

use std::error::Error;
use std::fs;

use seampact_family_python::{route_helpers_module, route_table};
use seampact_plan::server_forms::Refusals;
use seampact_target::TargetId;
use seampact_target_testing::{TestResult, reference_ir};

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/fastapi"
);
const ROUTES_OPENING: &str = "    routes=(";
// The argument after `routes`: the tuple before it is on one line or one item per line.
const NEXT_ARGUMENT: &str = "\n    error_base";
const ROUTE_CALL: &str = "_runtime.OperationRoute(";

// The string literals of each `OperationRoute(...)` call: operation id, name, path, methods.
fn literals_of_each_route(placement: &str) -> Result<Vec<Vec<String>>, String> {
    let (_, after_opening) = placement
        .split_once(ROUTES_OPENING)
        .ok_or("no routes tuple")?;
    let (routes, _) = after_opening
        .split_once(NEXT_ARGUMENT)
        .ok_or("no argument follows the routes tuple")?;

    Ok(routes
        .split(ROUTE_CALL)
        .skip(1)
        .map(|call| {
            call.split('"')
                .skip(1)
                .step_by(2)
                .map(str::to_owned)
                .collect()
        })
        .collect())
}

fn assert_routes_match(api: &str, oracle_case: &str) -> TestResult {
    let ir = reference_ir(api)?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let table = route_table(&ir, "", &mut refusals)?;
    let placement = fs::read_to_string(format!("{ORACLE}/{oracle_case}/generated/api/fastapi.py"))?;
    let written: Vec<Vec<String>> = table
        .iter()
        .map(|entry| {
            let mut literals = vec![
                entry.operation_id.to_string(),
                entry.name.clone(),
                entry.path(),
            ];

            literals.extend(entry.methods.iter().cloned());

            literals
        })
        .collect();

    assert!(refusals.is_empty(), "{:?}", refusals.into_refusals());
    assert_eq!(
        written,
        literals_of_each_route(&placement)?,
        "routes of {api}"
    );

    Ok(())
}

fn imports_wire_values(api: &str) -> Result<bool, Box<dyn Error>> {
    let ir = reference_ir(api)?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let table = route_table(&ir, "", &mut refusals)?;
    let module = route_helpers_module(&ir, &table, "The route names.", &mut refusals)?;

    Ok(format!("{:?}", module.import_groups).contains("wire_values"))
}

#[test]
fn only_an_api_with_a_path_parameter_imports_the_wire_values_module() -> Result<(), Box<dyn Error>>
{
    assert!(imports_wire_values("tasks")?, "tasks has path parameters");
    assert!(
        !imports_wire_values("tasksDevices")?,
        "tasksDevices has no path parameter"
    );

    Ok(())
}

#[test]
fn the_routes_of_the_tasks_api_are_the_one_x_routes() -> TestResult {
    assert_routes_match("tasks", "tasks")
}

#[test]
fn the_routes_of_an_api_with_headers_and_devices_are_the_one_x_routes() -> TestResult {
    assert_routes_match("tasksDevices", "tasks-devices")
}
