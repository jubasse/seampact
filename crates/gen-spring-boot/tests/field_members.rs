//! A member that may be absent or null is a `Field<T>`, so a handler can tell the two apart.

mod support;

use seampact_code_model::{JAVA, print_source_file};
use seampact_gen_spring_boot::object_record;
use seampact_ir::Schema;
use seampact_target_testing::{TestResult, json_at_mut, reference_ir_with};
use serde_json::json;

use support::{layout, reference_of, refusals};

#[test]
fn an_optional_and_nullable_member_is_a_field_of_its_value_type() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let title = json_at_mut(document, "/schemas/UpdateTask/properties/0")?;

        assert_eq!(title["name"], "title");
        title["nullable"] = json!(true);

        Ok(())
    })?;
    let reference = reference_of(ir)?;
    let layout = layout(&reference)?;
    let mut refusals = refusals();
    let Some(Schema::Object(update_task)) = reference.ir.schemas.get("UpdateTask") else {
        return Err("UpdateTask is no object".into());
    };
    let class_name = layout
        .schema_class(&update_task.id)
        .ok_or("no class for UpdateTask")?;

    let generated = object_record(class_name, update_task, &layout, &mut refusals)?;
    let record = print_source_file(&generated.source_file, &JAVA);

    assert!(record.contains("Field<String> title"), "{record}");
    assert!(
        record.contains("import io.github.jubasse.seampact.hooks.Field;"),
        "{record}"
    );
    // An optional member that is not nullable stays an `Optional`.
    assert!(record.contains("Optional<TaskState> state"), "{record}");
    assert_eq!(refusals.into_refusals(), Vec::new());

    Ok(())
}
