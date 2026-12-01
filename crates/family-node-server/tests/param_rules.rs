//! The rule the runtime reads each path and query param by.

use seampact_family_node_server::{
    list_rule, param_rule, path_param_rule, query_rule, scalar_decoding, source_of,
};
use seampact_ir::{OperationId, Param, TypeUse};
use seampact_target::IrLocation;
use seampact_target_testing::{TestResult, reference_ir_with};
use serde_json::{Value, json};

fn param(name: &str, type_use: &Value, wire: Option<&Value>) -> TestResult<Param> {
    let written = json!({ "name": name, "type": type_use, "required": true, "wire": wire });

    Ok(serde_json::from_value(written)?)
}

fn string_type(refinements: &Value) -> Value {
    json!({ "kind": "scalar", "type": "string", "refinements": refinements })
}

fn path_rule_text(refinements: &Value) -> TestResult<String> {
    let rule = path_param_rule(&param("id", &string_type(refinements), None)?);

    Ok(source_of(&rule))
}

#[test]
fn decodes_numbers_and_booleans_and_reads_anything_else_as_text() -> TestResult {
    let decoding = |type_use: Value| -> TestResult<&'static str> {
        Ok(scalar_decoding(&serde_json::from_value::<TypeUse>(
            type_use,
        )?))
    };
    let scalar = |name: &str| json!({ "kind": "scalar", "type": name, "refinements": {} });

    assert_eq!(decoding(scalar("integer"))?, "number");
    assert_eq!(decoding(scalar("number"))?, "number");
    assert_eq!(decoding(scalar("boolean"))?, "boolean");
    assert_eq!(decoding(scalar("string"))?, "text");
    assert_eq!(
        decoding(json!({ "kind": "enum", "enum": "State" }))?,
        "text"
    );
    assert_eq!(decoding(json!({ "kind": "tuple" }))?, "text");

    Ok(())
}

#[test]
fn a_path_param_without_a_length_has_the_plain_rule() -> TestResult {
    let rule = path_param_rule(&param("id", &string_type(&json!({})), None)?);

    assert_eq!(source_of(&rule), r#"{ "name": "id", "decoding": "text" }"#);
    assert_eq!(
        rule,
        param_rule(&param("id", &string_type(&json!({})), None)?, "id")
    );

    Ok(())
}

#[test]
fn a_uuid_path_param_encodes_in_36_characters() -> TestResult {
    let type_use =
        json!({ "kind": "scalar", "type": "string", "format": "uuid", "refinements": {} });
    let rule = path_param_rule(&param("id", &type_use, None)?);

    assert_eq!(
        source_of(&rule),
        r#"{ "name": "id", "decoding": "text", "encodedMaxLength": 36 }"#
    );

    Ok(())
}

#[test]
fn a_path_param_length_counts_12_per_code_point_unless_a_pattern_bounds_it_to_ascii() -> TestResult
{
    let encoded = |refinements: Value| -> TestResult<String> {
        Ok(path_rule_text(&refinements)?
            .rsplit(": ")
            .next()
            .unwrap_or_default()
            .trim_end_matches(" }")
            .to_owned())
    };
    let pattern = |source: &str| json!({ "maxLength": 10, "pattern": { "source": source, "normalized": source } });

    assert_eq!(encoded(json!({ "maxLength": 10 }))?, "120");
    assert_eq!(encoded(pattern("^[a-z0-9]+$"))?, "30");
    assert_eq!(encoded(pattern("[a-z]+"))?, "120");
    assert_eq!(encoded(pattern("^a|b$"))?, "120");
    assert_eq!(encoded(pattern("^(a|b)$"))?, "30");
    assert_eq!(encoded(pattern("^[a|b]$"))?, "30");
    assert_eq!(encoded(pattern("^a\\|b$"))?, "30");
    assert_eq!(encoded(pattern("^.+$"))?, "120");
    assert_eq!(encoded(pattern("^[^a]$"))?, "120");
    assert_eq!(encoded(pattern("^\\D$"))?, "120");
    assert_eq!(encoded(pattern("^\\d$"))?, "30");
    assert_eq!(encoded(pattern("^é$"))?, "120");
    assert_eq!(encoded(pattern("^a\\$"))?, "120");

    Ok(())
}

#[test]
fn a_query_param_is_read_by_its_wire_kind_and_without_a_wire_by_its_type() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let operation = ir
        .operations
        .iter()
        .find(|operation| operation.id.as_str() == "listTasks")
        .ok_or("no listTasks")?;
    let location = IrLocation::operation_location(0, operation.id.clone());
    let mut refusals = Vec::new();
    let rules: Vec<String> = operation
        .params
        .query
        .iter()
        .map(|param| source_of(&query_rule(param, &location, &location, &mut refusals)))
        .collect();

    assert_eq!(
        rules,
        [
            r#"{ "name": "state", "decoding": "repeatedList" }"#,
            r#"{ "name": "cursor", "decoding": "text" }"#,
            r#"{ "name": "limit", "decoding": "number" }"#,
            r#"{ "name": "sort", "decoding": "list" }"#,
        ]
    );
    assert_eq!(refusals, [] as [seampact_target::Refusal; 0]);
    assert_eq!(
        source_of(&query_rule(
            &param(
                "flag",
                &json!({ "kind": "scalar", "type": "boolean", "refinements": {} }),
                None
            )?,
            &location,
            &location,
            &mut refusals
        )),
        r#"{ "name": "flag", "decoding": "boolean" }"#
    );

    Ok(())
}

#[test]
fn a_list_of_numbers_names_the_decoding_of_its_items() -> TestResult {
    let wire = json!({ "kind": "list", "style": "form", "explode": true, "brackets": false });
    let items = json!({ "kind": "scalar", "type": "integer", "refinements": {} });
    let ids = param(
        "ids",
        &json!({ "kind": "array", "items": items }),
        Some(&wire),
    )?;
    let Some(wire) = &ids.wire else {
        return Err("no wire".into());
    };

    assert_eq!(
        source_of(&list_rule(&ids, wire)),
        r#"{ "name": "ids", "decoding": "repeatedList", "items": "number" }"#
    );

    Ok(())
}

#[test]
fn refuses_a_list_sent_as_brackets_and_a_style_other_than_form() -> TestResult {
    let location = IrLocation::operation_location(2, OperationId::from_static("search"));
    let wire_location = location.below(&["params", "query", "0", "wire"]);
    let text = json!({ "kind": "scalar", "type": "string", "refinements": {} });
    let brackets = param(
        "tags",
        &json!({ "kind": "array", "items": text }),
        Some(&json!({ "kind": "list", "style": "form", "explode": true, "brackets": true })),
    )?;
    let deep = param(
        "filter",
        &text,
        Some(
            &json!({ "kind": "object", "style": "deepObject", "explode": true, "brackets": false }),
        ),
    )?;
    let mut refusals = Vec::new();

    let _ = query_rule(&brackets, &location, &wire_location, &mut refusals);
    let _ = query_rule(&deep, &location, &wire_location, &mut refusals);

    assert_eq!(refusals.len(), 2);
    assert_eq!(refusals[0].code, "query.list.brackets.unsupported");
    assert_eq!(
        refusals[0].member.as_deref(),
        Some("/operations/2/params/query/0/wire/brackets")
    );
    assert_eq!(refusals[1].code, "query.wire.unsupported");
    assert_eq!(
        refusals[1].member.as_deref(),
        Some("/operations/2/params/query")
    );
    assert!(
        refusals[1]
            .message
            .contains("The query wire form of 'filter'")
    );

    Ok(())
}
