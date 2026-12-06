//! The links and lookups the route table and server module tests share.

use seampact_ir::{ContractIr, Operation};
use seampact_target::{Link, ValidatorsDescriptor};
use seampact_target_testing::{TestResult, reference_ir_with};
use serde_json::{Value, json};

pub(crate) const FROM_FILE: &str = "boundary/routes.ts";

pub(crate) fn tasks_ir() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |_| Ok(()))
}

pub(crate) fn operation<'ir>(ir: &'ir ContractIr, id: &str) -> TestResult<(usize, &'ir Operation)> {
    ir.operations
        .iter()
        .enumerate()
        .find(|(_, operation)| operation.id.as_str() == id)
        .ok_or_else(|| format!("no operation {id}").into())
}

fn reference(module: &str, export: &str) -> Value {
    json!({ "module": module, "export": export })
}

fn schema_exports(ir: &ContractIr) -> Value {
    let schemas: serde_json::Map<String, Value> = ir
        .schemas
        .iter()
        .map(|(id, _)| {
            (
                id.as_str().to_owned(),
                json!({
                    "input": reference("schemas", &format!("{}Input", id.as_str())),
                    "output": reference("schemas", &format!("{}Output", id.as_str())),
                }),
            )
        })
        .collect();

    Value::Object(schemas)
}

pub(crate) fn validators_descriptor_json(ir: &ContractIr, style: &str) -> Value {
    let operations: serde_json::Map<String, Value> = ir
        .operations
        .iter()
        .map(|operation| {
            let id = operation.id.as_str();

            (
                id.to_owned(),
                json!({ "input": reference("operations", &format!("{id}Input")) }),
            )
        })
        .collect();

    json!({
        "kind": "validators",
        "style": style,
        "schemas": schema_exports(ir),
        "operations": operations,
    })
}

pub(crate) fn validators_link(ir: &ContractIr, style: &str) -> TestResult<Link> {
    Ok(serde_json::from_value(json!({
        "descriptor": validators_descriptor_json(ir, style),
        "location": { "kind": "relative", "path": "validators" },
    }))?)
}

pub(crate) fn validators_descriptor(
    ir: &ContractIr,
    style: &str,
) -> TestResult<ValidatorsDescriptor> {
    let mut document = validators_descriptor_json(ir, style);

    document.as_object_mut().ok_or("no object")?.remove("kind");

    Ok(serde_json::from_value(document)?)
}

pub(crate) fn types_descriptor_json(ir: &ContractIr) -> Value {
    let operations: serde_json::Map<String, Value> = ir
        .operations
        .iter()
        .map(|operation| {
            let id = operation.id.as_str();

            (
                id.to_owned(),
                json!({
                    "input": reference("requests", &format!("{id}Input")),
                    "output": reference("answers", &format!("{id}Output")),
                    "errors": reference("errors", &format!("{id}Errors")),
                }),
            )
        })
        .collect();

    json!({
        "kind": "types",
        "style": "typescript",
        "schemas": schema_exports(ir),
        "operations": operations,
    })
}

pub(crate) fn types_link(ir: &ContractIr) -> TestResult<Link> {
    Ok(serde_json::from_value(json!({
        "descriptor": types_descriptor_json(ir),
        "location": { "kind": "relative", "path": "types" },
    }))?)
}
