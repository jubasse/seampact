//! Test helpers the generator targets share, a dev-dependency only: the reference IR with one
//! edit, the golden IRs, JSON pointers into them, links, and the refusals and files a target answers.

pub mod agreement;
mod committed_go_files;
mod every_form;
mod rust_crate;

use std::error::Error;

pub use committed_go_files::CommittedGoFiles;
pub use rust_crate::{assert_succeeds, cargo, cargo_doc, check_format, copy_rust_lock_file};
use seampact_ir::{ContractIr, Operation};
use seampact_target::{Generated, Link, Refusal, TargetFailure};
use serde_json::{Value, json};

pub use every_form::{
    add_declaration, add_enum, add_object, add_paging_positions, add_schema,
    answer_every_written_form, contract_with_every_form, contract_with_every_form_and_length,
    operation_mut, property, push, reference, reject_stripped_fields, text, with_members,
};

/// The result of a test or a test helper: any failure ends the test with its message.
pub type TestResult<Output = ()> = Result<Output, Box<dyn Error>>;

/// The directory of the reference contracts' recorded IR, one `<api>.json` each.
const REFERENCE_IR_DIRECTORY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/reference/ir"
);

/// The reference contract `api` (`tasks`, for example), as a decoded IR.
///
/// # Errors
///
/// When the recorded IR cannot be read or decoded.
pub fn reference_ir(api: &str) -> TestResult<ContractIr> {
    reference_ir_with(api, |_| Ok(()))
}

/// The reference contract `api` (`tasks`, for example) after `edit`, as a decoded IR.
///
/// # Errors
///
/// When the recorded IR cannot be read or decoded, or when `edit` fails.
pub fn reference_ir_with(
    api: &str,
    edit: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<ContractIr> {
    let text = std::fs::read_to_string(format!("{REFERENCE_IR_DIRECTORY}/{api}.json"))?;
    let mut document: Value = serde_json::from_str(&text)?;

    edit(&mut document)?;

    Ok(ContractIr::from_json_text(&document.to_string())?)
}

/// The directory of the golden fixtures, each set holding one `<api>.ir.json` per contract.
const GOLDEN_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/golden");

/// The names of the apis the reference contract has, sorted.
///
/// # Errors
///
/// When the golden set of the reference contract cannot be listed.
pub fn reference_api_names() -> TestResult<Vec<String>> {
    let mut apis = Vec::new();

    for entry in std::fs::read_dir(format!("{GOLDEN_DIRECTORY}/reference"))? {
        let name = entry?.file_name();
        let name = name.to_str().ok_or("a file name is no text")?;

        if let Some(api) = name.strip_suffix(".ir.json") {
            apis.push(api.to_owned());
        }
    }

    apis.sort_unstable();

    Ok(apis)
}

/// The recorded IR of the contract `api` of the golden set `set` (`pack-hal`, for example).
///
/// # Errors
///
/// When the recorded IR cannot be read or decoded.
pub fn golden_ir(set: &str, api: &str) -> TestResult<ContractIr> {
    let text = std::fs::read_to_string(format!("{GOLDEN_DIRECTORY}/{set}/{api}.ir.json"))?;

    Ok(ContractIr::from_json_text(&text)?)
}

/// The operation `id` of `ir`.
///
/// # Errors
///
/// When the IR has no such operation.
pub fn operation_named<'ir>(ir: &'ir ContractIr, id: &str) -> TestResult<&'ir Operation> {
    ir.operations
        .iter()
        .find(|operation| operation.id.as_str() == id)
        .ok_or_else(|| format!("the IR has no operation {id}").into())
}

/// A types link for `ir`, one entry per operation except `without`, each with the references
/// `operations/{input,output,errors}` and `<id>Input`, `<id>Output`, `<id>Errors`.
///
/// # Errors
///
/// When the link cannot be decoded.
pub fn types_link(ir: &ContractIr, without: Option<&str>) -> TestResult<Link> {
    let operations: serde_json::Map<String, Value> = ir
        .operations
        .iter()
        .filter(|operation| Some(operation.id.as_str()) != without)
        .map(|operation| {
            let id = operation.id.as_str();

            (
                id.to_owned(),
                json!({
                    "input": module_reference("operations/input", &format!("{id}Input")),
                    "output": module_reference("operations/output", &format!("{id}Output")),
                    "errors": module_reference("operations/errors", &format!("{id}Errors")),
                }),
            )
        })
        .collect();

    Ok(serde_json::from_value(json!({
        "descriptor": {
            "kind": "types",
            "style": "typescript",
            "schemas": {},
            "operations": operations,
        },
        "location": { "kind": "relative", "path": "types" },
    }))?)
}

/// A link to the fetch client written at `../client`, in the `error_style` (`result` or `throw`).
/// `method_of` gives the client method of each operation, which a test builds from the operation
/// id or from the client naming rules.
///
/// # Errors
///
/// When `method_of` fails or the link cannot be decoded.
pub fn client_link(
    ir: &ContractIr,
    error_style: &str,
    method_of: impl Fn(&Operation) -> TestResult<String>,
) -> TestResult<Link> {
    let mut operations = serde_json::Map::new();

    for operation in &ir.operations {
        let method = method_of(operation)?;

        operations.insert(
            operation.id.as_str().to_owned(),
            json!({ "method": method }),
        );
    }

    Ok(serde_json::from_value(json!({
        "descriptor": {
            "kind": "client",
            "style": "fetch",
            "errorStyle": error_style,
            "exports": {
                "createClient": module_reference("index", "createClient"),
                "Client": module_reference("index", "Client"),
                "ContractError": module_reference("index", "ContractError"),
                "CallOptions": module_reference("index", "CallOptions"),
            },
            "operations": operations,
        },
        "location": { "kind": "relative", "path": "../client" },
    }))?)
}

/// The reference of a link descriptor to the `export` of `module`.
#[must_use]
pub fn module_reference(module: &str, export: &str) -> Value {
    json!({ "module": module, "export": export })
}

/// The schema entries of a link descriptor of `ir`: each schema's `<id>Input` and `<id>Output`
/// exports of the module `schemas`.
#[must_use]
pub fn schema_exports(ir: &ContractIr) -> Value {
    let schemas: serde_json::Map<String, Value> = ir
        .schemas
        .iter()
        .map(|(id, _)| {
            let id = id.as_str();

            (
                id.to_owned(),
                json!({
                    "input": module_reference("schemas", &format!("{id}Input")),
                    "output": module_reference("schemas", &format!("{id}Output")),
                }),
            )
        })
        .collect();

    Value::Object(schemas)
}

/// The descriptor of validators of `ir` in the `style` (`standard-schema`, for example), one input
/// validator `<id>Input` of the module `operations` per operation.
#[must_use]
pub fn validators_descriptor_json(ir: &ContractIr, style: &str) -> Value {
    let operations: serde_json::Map<String, Value> = ir
        .operations
        .iter()
        .map(|operation| {
            let id = operation.id.as_str();

            (
                id.to_owned(),
                json!({ "input": module_reference("operations", &format!("{id}Input")) }),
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

/// A link to the validators of [`validators_descriptor_json`], written at `validators`.
///
/// # Errors
///
/// When the link cannot be decoded.
pub fn validators_link(ir: &ContractIr, style: &str) -> TestResult<Link> {
    Ok(serde_json::from_value(json!({
        "descriptor": validators_descriptor_json(ir, style),
        "location": { "kind": "relative", "path": "validators" },
    }))?)
}

/// The value at the JSON Pointer `pointer` of `document`.
///
/// # Errors
///
/// When `document` has no value there.
pub fn json_at_mut<'document>(
    document: &'document mut Value,
    pointer: &str,
) -> TestResult<&'document mut Value> {
    document
        .pointer_mut(pointer)
        .ok_or_else(|| format!("the IR has no {pointer}").into())
}

/// The array at the JSON Pointer `pointer` of `document`.
///
/// # Errors
///
/// When `document` has no value there, or the value is no array.
pub fn json_items_at_mut<'document>(
    document: &'document mut Value,
    pointer: &str,
) -> TestResult<&'document mut Vec<Value>> {
    json_at_mut(document, pointer)?
        .as_array_mut()
        .ok_or_else(|| format!("{pointer} is no array").into())
}

/// The index of the operation `operation_id` in the IR document's `operations`.
///
/// # Errors
///
/// When the document has no such operation.
pub fn operation_index(document: &Value, operation_id: &str) -> TestResult<usize> {
    document
        .get("operations")
        .and_then(Value::as_array)
        .and_then(|operations| {
            operations
                .iter()
                .position(|operation| operation.get("id") == Some(&json!(operation_id)))
        })
        .ok_or_else(|| format!("the IR has no operation {operation_id}").into())
}

/// The refusals of a target that refused the IR.
///
/// # Errors
///
/// When the target failed with an internal error instead.
pub fn refusals_of(failure: TargetFailure) -> TestResult<Vec<Refusal>> {
    match failure {
        TargetFailure::Refused(refused) => Ok(refused.0),
        TargetFailure::Internal(error) => Err(format!("expected refusals, got {error}").into()),
    }
}

/// The contents of the generated file at `path`.
///
/// # Errors
///
/// When the target wrote no file at `path`.
pub fn file_text(generated: &Generated, path: &str) -> TestResult<String> {
    generated
        .files
        .iter()
        .find(|file| file.path == path)
        .map(|file| file.contents.clone())
        .ok_or_else(|| format!("the target wrote no {path}").into())
}
