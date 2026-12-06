//! The route table values of what the plan holds typed: templates, the paging entry, the success
//! envelope and the response headers.

use crate::plan_entry_values::template_value;
use crate::route_table_source::source_of;
use seampact_ir::Template;
use seampact_target::IrLocation;
use seampact_target_testing::TestResult;
use serde_json::json;

fn template(raw: serde_json::Value) -> TestResult<Template> {
    Ok(serde_json::from_value(raw)?)
}

#[test]
fn a_template_the_runtime_cannot_render_is_refused_and_written_as_an_empty_text() -> TestResult {
    let mut refusals = Vec::new();
    let node = template(json!({ "kind": "text", "parts": [] }))?;

    assert_eq!(
        source_of(&template_value(&node, &IrLocation::root(), &mut refusals)),
        r#"{ "kind": "text", "text": "" }"#
    );
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "format.template.unsupported");

    Ok(())
}

#[test]
fn a_literal_template_keeps_a_json_null() -> TestResult {
    let node = template(json!({ "kind": "literal", "value": null }))?;

    assert_eq!(
        source_of(&template_value(&node, &IrLocation::root(), &mut Vec::new())),
        r#"{ "kind": "literal", "value": null }"#
    );

    Ok(())
}
