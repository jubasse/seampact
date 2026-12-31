//! The response body springdoc's annotations cannot name: refused as `nativeDocs.body`, with the
//! classes of the body written fully qualified.

mod support;

use seampact_gen_spring_boot::{OperationTypes, Springdoc, endpoints_types};
use seampact_target_testing::{TestResult, json_at_mut, operation_index, reference_ir_with};
use serde_json::json;

use support::{NoSpringPages, layout, reference_of, refusals};

const QUALIFIED_BODY: &str = "'java.util.List<java.util.List<com.example.api.schemas.Task>>'";

#[test]
fn a_list_of_lists_body_is_refused_naming_its_classes_qualified() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let index = operation_index(document, "getTask")?;
        let body = json_at_mut(document, &format!("/operations/{index}/responses/0/body"))?;

        *body = json!({
            "kind": "array",
            "items": { "kind": "array", "items": { "kind": "ref", "schema": "Task" } }
        });

        Ok(())
    })?;
    let reference = reference_of(ir)?;
    let layout = layout(&reference)?;
    let pages = NoSpringPages;
    let operation_types = OperationTypes::new(&layout, &pages);
    let mut refusals = refusals();

    endpoints_types(&layout, Some(&Springdoc), &operation_types, &mut refusals)?;

    let refused: Vec<(String, String)> = refusals
        .into_refusals()
        .into_iter()
        .map(|refusal| (refusal.code, refusal.message))
        .collect();

    assert_eq!(refused.len(), 1, "{refused:?}");

    let (code, message) = &refused[0];

    assert_eq!(code, "nativeDocs.body.unsupported");
    assert!(message.contains(QUALIFIED_BODY), "{message}");

    Ok(())
}
