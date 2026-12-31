//! A record never prints a sensitive value, whether it sits in the params or in an array's items.

mod support;

use seampact_code_model::{JAVA, print_source_file};
use seampact_gen_spring_boot::{GeneratedType, OperationTypes, object_record};
use seampact_ir::Schema;
use seampact_target::IrLocation;
use seampact_target_testing::{
    TestResult, json_at_mut, operation_index, reference_ir_with, with_members,
};
use serde_json::{Value, json};

use support::{NoSpringPages, layout, reference_of, refusals};

fn add_a_list_of_secrets_to_the_task(document: &mut Value) -> TestResult {
    let properties = json_at_mut(document, "/schemas/Task/properties")?
        .as_array_mut()
        .ok_or("the Task properties are no array")?;

    properties.push(json!({
        "deprecated": false,
        "docs": {},
        "extensions": {},
        "name": "secrets",
        "nullable": false,
        "optional": false,
        "origin": { "layer": "shared", "pointer": "/schemas/Task/properties/secrets" },
        "sensitive": false,
        "type": {
            "kind": "array",
            "items": { "kind": "scalar", "type": "string", "refinements": {}, "sensitive": true }
        }
    }));

    Ok(())
}

fn mark_the_task_id_of_get_task_sensitive(document: &mut Value) -> TestResult {
    let index = operation_index(document, "getTask")?;
    let parameter = json_at_mut(document, &format!("/operations/{index}/params/path/1"))?;

    assert_eq!(parameter["name"], "taskId");
    let type_use = json_at_mut(parameter, "/type")?;

    *type_use = with_members(type_use.take(), &json!({ "sensitive": true }));

    Ok(())
}

fn printed(generated: &GeneratedType) -> String {
    print_source_file(&generated.source_file, &JAVA)
}

fn assert_redacts(record: &str, member: &str) {
    assert!(
        record.contains(&format!("{member}=\" + TasksRedaction.REDACTED")),
        "{record}"
    );
    assert!(
        !record.contains(&format!("{member}=\" + {member}")),
        "{record}"
    );
}

#[test]
fn a_sensitive_scalar_in_array_items_is_redacted() -> TestResult {
    let ir = reference_ir_with("tasks", add_a_list_of_secrets_to_the_task)?;
    let reference = reference_of(ir)?;
    let layout = layout(&reference)?;
    let mut refusals = refusals();
    let Some(Schema::Object(task)) = reference.ir.schemas.get("Task") else {
        return Err("Task is no object".into());
    };
    let class_name = layout.schema_class(&task.id).ok_or("no class for Task")?;

    let generated = object_record(class_name, task, &layout, &mut refusals)?;

    assert_redacts(&printed(&generated), "secrets");
    assert_eq!(refusals.into_refusals(), Vec::new());

    Ok(())
}

#[test]
fn a_sensitive_path_parameter_is_redacted() -> TestResult {
    let ir = reference_ir_with("tasks", mark_the_task_id_of_get_task_sensitive)?;
    let reference = reference_of(ir)?;
    let layout = layout(&reference)?;
    let pages = NoSpringPages;
    let mut refusals = refusals();
    let kept = reference
        .kept
        .operations
        .iter()
        .find(|kept| {
            reference
                .ir
                .operations
                .get(kept.index)
                .is_some_and(|operation| operation.id.as_str() == "getTask")
        })
        .ok_or("getTask is not kept")?;
    let operation = &reference.ir.operations[kept.index];
    let at = IrLocation::operation_location(kept.index, operation.id.clone());

    let inputs = OperationTypes::new(&layout, &pages).input_types(operation, &at, &mut refusals)?;
    let path_record = inputs
        .iter()
        .find(|generated| generated.class_name.ends_with("GetTaskPath"))
        .ok_or("getTask has no path record")?;

    assert_redacts(&printed(path_record), "taskId");
    assert_eq!(refusals.into_refusals(), Vec::new());

    Ok(())
}
