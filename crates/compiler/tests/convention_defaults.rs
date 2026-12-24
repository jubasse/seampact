//! The default table of the conventions against the authoring schema it fills in for.

use std::error::Error;

use seampact_authoring::LayerSchemaKind;
use seampact_diagnostics::DiagnosticLayer;
use seampact_json::JsonValue;
use seampact_pipeline::{ConventionDefaultValue, convention_defaults};
use seampact_validate::validate_document;
use serde_json::json;

#[test]
fn every_convention_default_is_a_valid_convention_value() -> Result<(), Box<dyn Error>> {
    let mut document = json!({ "api": { "name": "t", "version": 1 }, "conventions": {} });
    let mut written = 0;

    for default in convention_defaults()? {
        let ConventionDefaultValue::Value { value, .. } = &default.value else {
            continue;
        };
        let leaf = default
            .path
            .split('.')
            .fold(&mut document["conventions"], |node, segment| {
                &mut node[segment]
            });

        *leaf = serde_json::to_value(value)?;
        written += 1;
    }

    assert_ne!(written, 0);

    let tree = JsonValue::try_from(document)?;
    let diagnostics = validate_document(LayerSchemaKind::Api, &tree, &DiagnosticLayer::Api)?;

    assert_eq!(diagnostics, Vec::new());

    Ok(())
}
