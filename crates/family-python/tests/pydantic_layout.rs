//! The names of an api's operation types: the placement names the 1.x `FastAPI` generator wrote
//! for the tasks api, and the collision of two operations that take one name.

use seampact_family_python::{OperationTypesLayout, api_layout};
use seampact_plan::server_forms::{KeptFormsRequest, Refusals, plan_kept_forms};
use seampact_target::TargetId;
use seampact_target_testing::{TestResult, reference_ir, reference_ir_with};

fn layout_with(
    ir: &seampact_ir::ContractIr,
    refusals: &mut Refusals,
) -> TestResult<OperationTypesLayout> {
    let kept = plan_kept_forms(
        ir,
        &KeptFormsRequest {
            target: TargetId::new("fastapi"),
            releases: &[],
        },
    )?
    .plan;

    Ok(api_layout(ir, &kept, refusals)?)
}

#[test]
fn the_placement_names_of_the_tasks_api_are_the_one_x_names() -> TestResult {
    let ir = reference_ir("tasks")?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let layout = layout_with(&ir, &mut refusals)?;
    let archive = layout
        .operations
        .get("archiveTask")
        .ok_or("no archiveTask")?;

    assert!(refusals.is_empty(), "{:?}", refusals.into_refusals());
    assert_eq!(layout.handler_factories, "TasksHandlerFactories");
    assert_eq!(
        layout.unexpected_error_listener,
        "TasksUnexpectedErrorListener"
    );
    assert_eq!(layout.bind_function, "bind_tasks");
    assert_eq!(layout.contract_error, "TasksContractError");
    assert_eq!(archive.method, "archive_task");
    assert_eq!(archive.request, "ArchiveTaskRequest");
    assert_eq!(
        layout.endpoints_owners().get(archive.endpoints.as_str()),
        Some(&archive.owner_attribute.as_str())
    );

    Ok(())
}

#[test]
fn the_operations_of_one_resource_share_one_endpoints_protocol() -> TestResult {
    let ir = reference_ir("tasks")?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let layout = layout_with(&ir, &mut refusals)?;
    let owners = layout.endpoints_owners();
    let protocols: Vec<&str> = layout
        .operations
        .values()
        .map(|names| names.endpoints.as_str())
        .collect();

    assert!(protocols.len() > owners.len());
    assert!(refusals.is_empty());

    Ok(())
}

#[test]
fn two_operations_that_take_one_name_are_refused_as_a_collision() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let operations = document
            .get_mut("operations")
            .and_then(|operations| operations.as_array_mut())
            .ok_or("no operations")?;
        let first = operations.first().ok_or("no operation")?["name"].clone();

        operations.get_mut(1).ok_or("one operation")?["name"] = first;

        Ok(())
    })?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));

    layout_with(&ir, &mut refusals)?;

    let found = refusals.into_refusals();

    assert!(
        found.iter().any(|refusal| refusal.code == "name.collision"
            && refusal.message.contains("'ArchiveTaskResponse200'")
            && refusal
                .operation
                .as_ref()
                .is_some_and(|id| id.as_str() == "assignTask")),
        "{found:?}"
    );

    Ok(())
}
