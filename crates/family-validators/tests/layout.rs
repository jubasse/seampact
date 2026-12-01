//! The layout of the validators exports on the reference contract with one edit each.

use seampact_family_validators::plan_validators_layout;
use seampact_plan::SchemaDirection;
use seampact_target_testing::{TestResult, json_at_mut, reference_ir_with, refusals_of};
use serde_json::json;

/// The reference contract every test edits.
const TASKS_API: &str = "tasks";

#[test]
fn names_each_validator_after_its_type_with_the_schema_suffix() -> TestResult {
    let ir = reference_ir_with(TASKS_API, |_| Ok(()))?;

    let layout = plan_validators_layout(&ir)?;

    assert_eq!(
        layout.schema_export_names.get("Task").map(String::as_str),
        Some("TaskSchema")
    );
    assert_eq!(
        layout
            .operation_export_names
            .get("archiveTask")
            .map(String::as_str),
        Some("ArchiveTaskInputSchema")
    );
    assert_eq!(layout.schema_export_names.len(), ir.schemas.len());
    assert_eq!(layout.operation_export_names.len(), ir.operations.len());

    Ok(())
}

#[test]
fn lists_the_known_directions_of_a_schema_in_direction_order() -> TestResult {
    let ir = reference_ir_with(TASKS_API, |document| {
        *json_at_mut(document, "/schemas/Task/directions")? = json!(["output", "input", "output"]);

        Ok(())
    })?;

    let layout = plan_validators_layout(&ir)?;

    assert_eq!(
        layout.schema_directions.get("Task").map(Vec::as_slice),
        Some([SchemaDirection::Input, SchemaDirection::Output].as_slice())
    );

    Ok(())
}

#[test]
fn an_unknown_direction_is_refused_where_it_is_written() -> TestResult {
    let ir = reference_ir_with(TASKS_API, |document| {
        *json_at_mut(document, "/schemas/Task/directions")? = json!(["input", "sideways"]);

        Ok(())
    })?;

    let Err(failure) = plan_validators_layout(&ir) else {
        return Err("the layout was planned".into());
    };
    let refusals = refusals_of(failure)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "ir.value.unknown");
    assert_eq!(
        refusals[0].member.as_deref(),
        Some("/schemas/Task/directions/1")
    );

    Ok(())
}

#[test]
fn two_schemas_that_take_one_export_name_are_refused() -> TestResult {
    let ir = reference_ir_with(TASKS_API, |document| {
        let task_name = json_at_mut(document, "/schemas/Task/name")?.clone();

        *json_at_mut(document, "/schemas/Draft/name")? = task_name;

        Ok(())
    })?;

    let Err(failure) = plan_validators_layout(&ir) else {
        return Err("the layout was planned".into());
    };
    let refusals = refusals_of(failure)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "export.name.duplicate");
    assert_eq!(refusals[0].member.as_deref(), Some("/schemas/Task/name"));

    Ok(())
}
