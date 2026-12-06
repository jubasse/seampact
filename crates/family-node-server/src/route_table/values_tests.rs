//! The params members, template slots, framework-route check and input rules type of a route table.

use crate::template_writes_slot::template_writes_slot;
use seampact_ir::Template;
use seampact_target_testing::TestResult;
use serde_json::json;

fn template(raw: serde_json::Value) -> TestResult<Template> {
    Ok(serde_json::from_value(raw)?)
}

#[test]
fn a_template_writes_a_slot_as_a_slot_in_a_text_an_item_an_each_or_a_member() -> TestResult {
    let slot = |name: &str| json!({ "kind": "slot", "slot": name, "path": [] });
    let text = template(
        json!({ "kind": "text", "parts": [{ "kind": "text", "text": "a" }, slot("page")] }),
    )?;
    let array = template(json!({ "kind": "array", "items": [slot("page")] }))?;
    let each = template(json!({ "kind": "each", "of": "items", "as": slot("page") }))?;
    let object = template(json!({
        "kind": "object",
        "members": [{ "name": { "kind": "slot", "slot": "page" }, "value": { "kind": "literal", "value": 1 } }],
    }))?;

    for node in [&text, &array, &each, &object] {
        assert!(template_writes_slot(node, "page"));
        assert!(!template_writes_slot(node, "other"));
    }

    assert!(!template_writes_slot(
        &template(json!({ "kind": "literal", "value": "page" }))?,
        "page"
    ));
    assert!(!template_writes_slot(
        &template(json!({ "kind": "tuple" }))?,
        "page"
    ));

    Ok(())
}
