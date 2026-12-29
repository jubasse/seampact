//! The agreement contract as far as the types of the Rust and Go servers hold it, and the rows of its table that the
//! Rust readers then run.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;

use seampact_ir::ContractIr;
use serde_json::{Value, json};

use crate::{TestResult, add_object, add_schema, json_at_mut, property, reference, text};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");
const DEEP_TEXT_MEMBERS: usize = 120;
const DEEP_VARIANTS: [(&str, &str); 3] = [
    ("one", "DeepNoticeOne"),
    ("two", "DeepNoticeTwo"),
    ("three", "DeepNoticeThree"),
];

/// The schemas the table names and the readers do not run, with why.
const LEFT_OUT_SCHEMAS: &[(&str, &str)] = &[
    ("Counts", "map"),
    ("Day", "format date"),
    ("IgnoreKeys", "unknown keys ignored"),
    ("KeepKeys", "unknown keys kept"),
    ("Owner", "narrowed enum"),
    ("Tags", "root list, which has no type in `schemas`"),
];
/// The schemas that go with those, which no row names.
const LEFT_OUT_CHILDREN: &[&str] = &["IgnoreChild", "KeepChild"];
/// The members removed from a schema whose other rows run, with why.
const LEFT_OUT_MEMBERS: &[(&str, &str, &str)] = &[
    ("Formats", "email", "format email"),
    ("Formats", "uri", "format uri"),
    ("Formats", "uriReference", "format uri-reference"),
    ("Formats", "big", "format int64"),
    ("Formats", "amount", "format decimal"),
    ("PatchArticle", "publishOn", "format date"),
    ("SubtreeKeys", "inner", "unknown keys ignored"),
];

/// Adds `Listed`, a list with bounds and lists of checked and nested values, which the contract lacks.
fn add_listed(document: &mut Value) -> TestResult {
    let required = json!({});
    let optional = json!({ "optional": true });
    let scalar = |refinements: Value| json!({ "kind": "scalar", "type": "string", "refinements": refinements });
    let names = json!({
        "kind": "array",
        "items": scalar(json!({ "minLength": 2 })),
        "minItems": 2,
        "maxItems": 3,
    });
    let id = json!({ "kind": "scalar", "type": "string", "format": "uuid", "refinements": {} });
    let code = scalar(json!({ "pattern": { "normalized": "^[a-z]+$", "source": "^[a-z]+$" } }));
    let children = json!({ "kind": "array", "items": reference("StrictChild") });

    add_object(
        document,
        "Listed",
        &["listed"],
        &[
            property("names", &names, &required),
            property("id", &id, &optional),
            property("code", &code, &optional),
            property("child", &reference("StrictChild"), &optional),
            property("children", &children, &optional),
        ],
    )
}

/// Adds `Edges`, whose members reach what no schema of the contract does: a bound between two integers, a step past
/// every integer, a list in a list, the names a reader gives to its own values, and those of the functions it calls,
/// ahead of the members that have them called, and a
/// date-time whose text has rules of its own.
fn add_edges(document: &mut Value) -> TestResult {
    let optional = json!({ "optional": true });
    let integer = |refinements: Value| json!({ "kind": "scalar", "type": "integer", "refinements": refinements });
    let checked = json!({ "kind": "scalar", "type": "string", "refinements": { "minLength": 1 } });
    let list = |items: Value| json!({ "kind": "array", "items": items });
    let boolean = json!({ "kind": "scalar", "type": "boolean", "refinements": {} });
    let formatted = |format: &str| json!({ "kind": "scalar", "type": "string", "format": format, "refinements": {} });
    let short_utc_time = json!({
        "kind": "scalar",
        "type": "string",
        "format": "date-time",
        "refinements": { "maxLength": 20, "pattern": { "normalized": "Z$", "source": "Z$" } },
    });

    add_object(
        document,
        "Edges",
        &["edges"],
        &[
            property(
                "atLeastHalf",
                &integer(json!({ "minimum": "0.5" })),
                &optional,
            ),
            property(
                "atMostLessHalf",
                &integer(json!({ "maximum": "-0.5" })),
                &optional,
            ),
            property("step", &integer(json!({ "multipleOf": "1e30" })), &optional),
            property("grid", &list(list(checked.clone())), &optional),
            property("value", &checked, &optional),
            property("issues", &checked, &optional),
            property("object", &checked, &optional),
            property("isUuid", &boolean, &optional),
            property("isDateTime", &boolean, &optional),
            property("buildValue", &boolean, &optional),
            property("owner", &formatted("uuid"), &optional),
            property("since", &formatted("date-time"), &optional),
            property("until", &short_utc_time, &optional),
        ],
    )
}

/// The optional text members that make a schema wide.
fn wide_members() -> Vec<Value> {
    let optional = json!({ "optional": true });

    (0..DEEP_TEXT_MEMBERS)
        .map(|index| property(&format!("text{index}"), &text(), &optional))
        .collect()
}

/// Adds `Deep`, a wide schema that holds itself and a list of itself: no reader takes more stack for each level.
fn add_deep(document: &mut Value) -> TestResult {
    let optional = json!({ "optional": true });
    let kids = json!({ "kind": "array", "items": reference("Deep") });
    let mut properties = wide_members();

    properties.push(property("next", &reference("Deep"), &optional));
    properties.push(property("kids", &kids, &optional));

    add_object(document, "Deep", &["deep"], &properties)
}

/// Adds `DeepNotice`, a union of wide variants that each hold the union.
fn add_deep_notice(document: &mut Value) -> TestResult {
    let optional = json!({ "optional": true });
    let mut properties = wide_members();

    properties.push(property("next", &reference("DeepNotice"), &optional));

    for (tag, schema) in DEEP_VARIANTS {
        add_object(document, schema, &["deep", "notice", tag], &properties)?;
    }

    let variants = DEEP_VARIANTS.map(|(tag, schema)| json!({ "tag": tag, "schema": schema }));
    let union = json!({
        "kind": "union",
        "tag": { "in": "body", "property": "kind" },
        "variants": variants,
    });

    add_schema(document, "DeepNotice", &["deep", "notice"], &union)
}

fn remove_what_is_left_out(document: &mut Value) -> TestResult {
    let schemas = json_at_mut(document, "/schemas")?
        .as_object_mut()
        .ok_or("the schemas are no object")?;
    let left_out = LEFT_OUT_SCHEMAS.iter().map(|(schema, _)| schema);

    for schema in left_out.chain(LEFT_OUT_CHILDREN) {
        schemas.remove(*schema);
    }

    for (schema, member, _) in LEFT_OUT_MEMBERS {
        json_at_mut(document, &format!("/schemas/{schema}/properties"))?
            .as_array_mut()
            .ok_or("the properties are no list")?
            .retain(|property| property["name"] != *member);
    }

    Ok(())
}

/// The golden IR of the agreement contract without its operations and what those types do not hold.
///
/// # Errors
///
/// When the golden IR cannot be read or no longer holds what is removed from it.
pub fn agreement_ir() -> TestResult<ContractIr> {
    let recorded = fs::read_to_string(format!("{FIXTURES}/golden/agreement/agreement.ir.json"))?;
    let mut document: Value = serde_json::from_str(&recorded)?;

    *json_at_mut(&mut document, "/operations")? = json!([]);
    remove_what_is_left_out(&mut document)?;
    add_listed(&mut document)?;
    add_edges(&mut document)?;
    add_deep(&mut document)?;
    add_deep_notice(&mut document)?;

    Ok(ContractIr::from_json_text(&document.to_string())?)
}

/// The rows of the table as one test of the generated crate, and how many it runs and leaves out.
#[derive(Debug, Clone)]
pub struct TableRows {
    /// The test, in Rust.
    pub source: String,
    /// How many rows it runs.
    pub run: usize,
    /// How many it leaves out, by reason.
    pub left_out: BTreeMap<&'static str, usize>,
}

/// Why the readers do not run `row`; none when they do.
fn left_out_reason(row: &Value) -> Option<&'static str> {
    if row["direction"] != "input" {
        return Some("output direction, which serde writes");
    }

    let of_the_schema = LEFT_OUT_SCHEMAS
        .iter()
        .find(|(schema, _)| row["schema"] == *schema)
        .map(|(_, reason)| *reason);

    of_the_schema.or_else(|| {
        LEFT_OUT_MEMBERS
            .iter()
            .find(|(schema, member, _)| {
                row["schema"] == *schema && row["payload"].get(member).is_some()
            })
            .map(|(_, _, reason)| *reason)
    })
}

/// The call that compares the answer to the body of `row` with what the table expects.
fn comparison(row: &Value) -> TestResult<String> {
    let id = row["id"].as_str().ok_or("a row without an id")?;
    let schema = row["schema"].as_str().ok_or("a row without a schema")?;
    let body = match row["payloadText"].as_str() {
        Some(written) => written.to_owned(),
        None => row
            .get("payload")
            .ok_or("a row without a payload")?
            .to_string(),
    };
    let accepted = row["expected"] == "accept";

    Ok(format!(
        "    compare({id:?}, answer({body:?}, schemas::{schema}::from_input), {accepted}, &mut otherwise);\n"
    ))
}

/// The rows of the agreement table for the Rust readers.
///
/// # Errors
///
/// When the table cannot be read.
pub fn table_rows() -> TestResult<TableRows> {
    let table = fs::read_to_string(format!("{FIXTURES}/validator-agreement/table.json"))?;
    let table: Value = serde_json::from_str(&table)?;
    let rows = table
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("the table has no rows")?;
    let mut calls = String::new();
    let mut run = 0;
    let mut left_out = BTreeMap::new();

    for row in rows {
        if let Some(reason) = left_out_reason(row) {
            *left_out.entry(reason).or_insert(0) += 1;

            continue;
        }

        write!(calls, "{}", comparison(row)?)?;
        run += 1;
    }

    let source = format!(
        "fn compare(row: &'static str, answer: Answer, accepted: bool, otherwise: &mut Vec<&'static str>) {{\n    \
         if (answer == Answer::Converted) != accepted {{\n        otherwise.push(row);\n    }}\n}}\n\n\
         #[test]\nfn the_rows_of_the_table_are_answered_as_expected() {{\n    let mut otherwise = Vec::new();\n\n\
         {calls}\n    assert_eq!(otherwise, Vec::<&str>::new());\n}}\n"
    );

    Ok(TableRows {
        source,
        run,
        left_out,
    })
}
