//! The links and lookups the route table and server module tests share.

use seampact_ir::{ContractIr, Operation};
use seampact_target::{Link, ValidatorsDescriptor};
use seampact_target_testing::{TestResult, module_reference, reference_ir_with, schema_exports};
use serde_json::{Value, json};

pub(crate) use seampact_target_testing::{validators_descriptor_json, validators_link};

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
                    "input": module_reference("requests", &format!("{id}Input")),
                    "output": module_reference("answers", &format!("{id}Output")),
                    "errors": module_reference("errors", &format!("{id}Errors")),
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
