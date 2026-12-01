//! The route table's source values and their printing, on the edge values of JavaScript's
//! `JSON.stringify`, key order and number text.

use seampact_family_node_server::{SourceExpression, SourceValue, is_slot, json_value, source_of};
use seampact_ir::Template;
use seampact_js::FiniteNumber;
use seampact_json::JsonValue;
use seampact_target_testing::TestResult;
use serde_json::json;

fn number(value: f64) -> TestResult<SourceValue> {
    let finite = FiniteNumber::new(value).ok_or("not a finite number")?;

    Ok(SourceValue::Number(finite))
}

#[test]
fn prints_a_string_as_json_does() {
    assert_eq!(source_of(&SourceValue::text("a\"b\\c\n")), r#""a\"b\\c\n""#);
    assert_eq!(source_of(&SourceValue::text("\u{2028}")), "\"\u{2028}\"");
    assert_eq!(source_of(&SourceValue::text("\u{1F600}")), "\"\u{1F600}\"");
    assert_eq!(source_of(&SourceValue::text("\u{1}")), r#""\u0001""#);
}

#[test]
fn prints_a_number_as_javascript_writes_it() -> TestResult {
    assert_eq!(source_of(&number(1e21)?), "1e+21");
    assert_eq!(source_of(&number(0.000_000_1)?), "1e-7");
    assert_eq!(source_of(&number(-0.0)?), "0");
    assert_eq!(source_of(&number(1.5)?), "1.5");
    assert_eq!(
        source_of(&SourceValue::integer(9_007_199_254_740_993)),
        "9007199254740992"
    );
    assert_eq!(source_of(&SourceValue::integer(1_048_576)), "1048576");

    Ok(())
}

#[test]
fn prints_an_object_member_names_in_javascript_key_order_and_leaves_out_the_undefined() {
    let object = SourceValue::object([
        ("b", SourceValue::Boolean(true)),
        ("10", SourceValue::integer(1)),
        ("gone", SourceValue::Undefined),
        ("9", SourceValue::Null),
        ("a", SourceValue::text("x")),
    ]);

    assert_eq!(
        source_of(&object),
        r#"{ "9": null, "10": 1, "b": true, "a": "x" }"#
    );
}

#[test]
fn a_member_given_twice_keeps_its_place_and_its_last_value() {
    let object = SourceValue::object([
        ("a", SourceValue::integer(1)),
        ("b", SourceValue::integer(2)),
        ("a", SourceValue::integer(3)),
    ]);

    assert_eq!(source_of(&object), r#"{ "a": 3, "b": 2 }"#);
}

#[test]
fn prints_empty_and_nested_values_with_the_typescript_spacing() {
    assert_eq!(source_of(&SourceValue::object([])), "{  }");
    assert_eq!(source_of(&SourceValue::List(Vec::new())), "[]");
    assert_eq!(
        source_of(&SourceValue::List(vec![
            SourceValue::Undefined,
            SourceValue::object([("k", SourceValue::List(vec![SourceValue::Null]))]),
        ])),
        r#"[undefined, { "k": [null] }]"#
    );
    assert_eq!(source_of(&SourceValue::Undefined), "undefined");
}

#[test]
fn an_expression_is_written_as_is() {
    let expression = SourceValue::Expression(SourceExpression::new("validators0.Task"));

    assert_eq!(source_of(&expression), "validators0.Task");
}

#[test]
fn a_json_value_is_written_with_its_own_member_order_and_number_text()
-> Result<(), serde_json::Error> {
    let value: JsonValue =
        serde_json::from_value(json!({ "b": 1.0, "10": [true, null], "a": "x" }))?;

    assert_eq!(
        source_of(&json_value(Some(&value))),
        r#"{"10":[true,null],"b":1,"a":"x"}"#
    );
    assert_eq!(json_value(None), SourceValue::Undefined);

    Ok(())
}

#[test]
fn a_slot_is_a_template_that_is_that_slot_only() -> Result<(), serde_json::Error> {
    let slot: Template =
        serde_json::from_value(json!({ "kind": "slot", "slot": "items", "path": [] }))?;
    let text: Template = serde_json::from_value(json!({
        "kind": "text",
        "parts": [{ "kind": "slot", "slot": "items", "path": [] }]
    }))?;
    let unknown: Template = serde_json::from_value(json!({ "kind": "tuple", "slot": "items" }))?;

    assert!(is_slot(&slot, "items"));
    assert!(!is_slot(&slot, "other"));
    assert!(!is_slot(&text, "items"));
    assert!(!is_slot(&unknown, "items"));

    Ok(())
}
