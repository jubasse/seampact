//! The reader of the document a framework's docs follow: what it refuses and what it reads.

use seampact_family_node_server::{NativeDocsContract, read_native_docs_document};
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_target::{NativeDocsDocument, Refusal};
use seampact_target_testing::{TestResult, reference_ir_with};
use serde_json::{Value, json};

fn document(name: Option<&str>, body: Value) -> TestResult<NativeDocsDocument> {
    let JsonValue::Object(document) = serde_json::from_value::<JsonValue>(body)? else {
        return Err("the document is no object".into());
    };

    Ok(NativeDocsDocument {
        name: name.map(str::to_owned),
        document,
    })
}

fn operation_ids(ir: &ContractIr) -> Vec<&str> {
    ir.operations
        .iter()
        .map(|operation| operation.id.as_str())
        .collect()
}

fn documenting_every_operation(ir: &ContractIr) -> Value {
    let mut item = serde_json::Map::new();

    for (index, id) in operation_ids(ir).into_iter().enumerate() {
        item.insert(
            format!("/route-{index}"),
            json!({ "get": { "operationId": id } }),
        );
    }

    json!({ "paths": item, "components": { "schemas": { "Task": {} } } })
}

fn read<'document>(
    given: Option<&'document NativeDocsDocument>,
    ir: &ContractIr,
) -> (Option<NativeDocsContract<'document>>, Vec<Refusal>) {
    let mut refusals = Vec::new();
    let contract = read_native_docs_document(given, ir, &mut refusals);

    (contract, refusals)
}

#[test]
fn no_document_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let (contract, refusals) = read(None, &ir);

    assert!(contract.is_none());
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "nativeDocs.document.missing");

    Ok(())
}

#[test]
fn a_document_whose_paths_is_no_object_is_malformed() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;

    for body in [json!({}), json!({ "paths": [] }), json!({ "paths": null })] {
        let given = document(None, body.clone())?;
        let (contract, refusals) = read(Some(&given), &ir);

        assert!(contract.is_none(), "{body}");
        assert_eq!(refusals.len(), 1, "{body}");
        assert_eq!(refusals[0].code, "nativeDocs.document.malformed");
    }

    Ok(())
}

#[test]
fn each_operation_the_document_lacks_is_refused_with_the_document_named() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let given = document(Some("admin"), json!({ "paths": {} }))?;
    let (contract, refusals) = read(Some(&given), &ir);

    assert!(contract.is_none());
    assert_eq!(refusals.len(), ir.operations.len());
    assert_eq!(refusals[0].code, "nativeDocs.operation.missing");
    assert_eq!(
        refusals[0].message,
        format!(
            "The document 'admin' does not describe the operation '{}' this entry generates.",
            ir.operations[0].id.as_str()
        )
    );
    assert_eq!(refusals[0].operation.as_ref(), Some(&ir.operations[0].id));

    let unnamed = document(None, json!({ "paths": {} }))?;
    let (_, unnamed_refusals) = read(Some(&unnamed), &ir);

    assert!(
        unnamed_refusals[0]
            .message
            .starts_with("The document of the api does not describe")
    );

    Ok(())
}

#[test]
fn reads_the_operations_by_id_and_the_components() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let given = document(None, documenting_every_operation(&ir))?;
    let (contract, refusals) = read(Some(&given), &ir);
    let contract = contract.ok_or("the document was refused")?;
    let first = ir.operations[0].id.as_str();

    assert_eq!(refusals, vec![]);
    assert_eq!(contract.operations.len(), ir.operations.len());
    assert_eq!(contract.operations[first].method, "get");
    assert_eq!(contract.operations[first].path, "/route-0");
    assert!(contract.components.contains_key("schemas"));

    Ok(())
}

#[test]
fn a_document_without_components_reads_as_an_empty_object_and_odd_items_are_skipped() -> TestResult
{
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let mut body = documenting_every_operation(&ir);

    body["components"] = json!([]);
    body["paths"]["/skipped"] = json!("not an object");
    body["paths"]["/numeric-id"] = json!({ "post": { "operationId": 7 } });

    let given = document(None, body)?;
    let (contract, _) = read(Some(&given), &ir);
    let contract = contract.ok_or("the document was refused")?;

    assert!(contract.components.is_empty());
    assert_eq!(contract.operations.len(), ir.operations.len());

    Ok(())
}

#[test]
fn the_last_of_two_operations_with_one_id_wins() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let mut body = documenting_every_operation(&ir);
    let first = ir.operations[0].id.as_str();

    body["paths"]["/again"] = json!({ "put": { "operationId": first } });

    let given = document(None, body)?;
    let (contract, _) = read(Some(&given), &ir);
    let contract = contract.ok_or("the document was refused")?;

    assert_eq!(contract.operations[first].method, "put");
    assert_eq!(contract.operations[first].path, "/again");

    Ok(())
}
