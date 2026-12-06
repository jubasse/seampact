//! The one reader of the seampact document a framework's docs follow: per operation id its method,
//! path and operation object, and the components of the document. Every docs placement reads the
//! document through it.

use std::borrow::Cow;

use indexmap::IndexMap;
use seampact_ir::ContractIr;
use seampact_js::js_key_order;
use seampact_json::{JsonObject, object_of, text_of};
use seampact_target::{NativeDocsDocument, Refusal};

use crate::refusal_code;

/// One operation the document describes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DocumentedOperation<'document> {
    /// The path item's method, lowercase.
    pub method: &'static str,
    /// The path item's path.
    pub path: &'document str,
    /// The operation object.
    pub operation: &'document JsonObject,
}

/// What a docs placement reads of the document: its operations by id and its components.
#[derive(Debug, Clone, PartialEq)]
pub struct NativeDocsContract<'document> {
    /// The documented operations by operation id, the last of two with one id winning.
    pub operations: IndexMap<&'document str, DocumentedOperation<'document>>,
    /// The document's `components`, an empty object when it has none.
    pub components: Cow<'document, JsonObject>,
}

const PATH_ITEM_METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

/// The contract of the passed document, or nothing with the refusals pushed: no document, a
/// document without `paths`, or an operation of the IR the document does not describe.
pub fn read_native_docs_document<'document>(
    given: Option<&'document NativeDocsDocument>,
    ir: &ContractIr,
    refusals: &mut Vec<Refusal>,
) -> Option<NativeDocsContract<'document>> {
    let Some(given) = given else {
        refusals.push(Refusal::new(
            refusal_code::NATIVE_DOCS_DOCUMENT_MISSING,
            "The `nativeDocs` artefact is on and the request carries no document of the api to follow.",
            "Generate through the seampact CLI, which emits the api's OpenAPI document and passes it, or drop `nativeDocs` from the artefacts.",
        ));

        return None;
    };

    let Some(paths) = object_of(given.document.get("paths")) else {
        refusals.push(Refusal::new(
            refusal_code::NATIVE_DOCS_DOCUMENT_MALFORMED,
            "The document passed to `nativeDocs` has no `paths` object.",
            "Pass the document the seampact OpenAPI emitter wrote for this api.",
        ));

        return None;
    };

    let operations = documented_operations(paths);
    let missing: Vec<_> = ir
        .operations
        .iter()
        .filter(|operation| !operations.contains_key(operation.id.as_str()))
        .collect();

    for operation in &missing {
        refusals.push(
            Refusal::new(
                refusal_code::NATIVE_DOCS_OPERATION_MISSING,
                format!(
                    "The document {} does not describe the operation '{}' this entry generates.",
                    document_label(given),
                    operation.id.as_str()
                ),
                "Choose, with `document` on the target entry, the document that holds every route the entry generates.",
            )
            .with_operation(Some(operation.id.clone())),
        );
    }

    if !missing.is_empty() {
        return None;
    }

    let components = match object_of(given.document.get("components")) {
        Some(components) => Cow::Borrowed(components),
        None => Cow::Owned(JsonObject::new()),
    };

    Some(NativeDocsContract {
        operations,
        components,
    })
}

fn document_label(given: &NativeDocsDocument) -> String {
    match &given.name {
        None => "of the api".to_owned(),
        Some(name) => format!("'{name}'"),
    }
}

fn documented_operations(paths: &JsonObject) -> IndexMap<&str, DocumentedOperation<'_>> {
    let mut operations = IndexMap::new();

    for (path, item) in js_key_order(paths.iter()) {
        let Some(item) = object_of(Some(item)) else {
            continue;
        };

        for method in PATH_ITEM_METHODS {
            let Some(operation) = object_of(item.get(method)) else {
                continue;
            };
            let Some(operation_id) = text_of(operation.get("operationId")) else {
                continue;
            };

            operations.insert(
                operation_id,
                DocumentedOperation {
                    method,
                    path: path.as_str(),
                    operation,
                },
            );
        }
    }

    operations
}

#[cfg(test)]
mod tests;
