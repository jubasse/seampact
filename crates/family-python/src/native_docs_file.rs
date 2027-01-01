//! `native_docs.json`, which `nativeDocs` adds beside the placement: the operation object of
//! each kept operation, taken by its `operationId` from the seampact OpenAPI document the runner
//! hands the generator, with the path and method it sits under, and the document's components
//! those operations reach. The runtime places each object at that path under the entry's `mount`
//! in the framework's own document (`FastAPI`'s, Django Ninja's).

use std::collections::BTreeMap;

use indexmap::IndexMap;
use seampact_json::{JsonObject, JsonValue, canonical_document};
use seampact_plan::server_forms::Refusals;
use seampact_target::{GeneratedFile, IrLocation, NativeDocsDocument};

/// The path of the file, beside the placement.
pub const NATIVE_DOCS_FILE: &str = "native_docs.json";

const HTTP_METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];
const COMPONENTS: &str = "components";
const REF: &str = "$ref";
const COMPONENT_REF_PREFIX: &str = "#/components/";
const SECURITY: &str = "security";
const SECURITY_SCHEMES: &str = "securitySchemes";
const NO_DOCUMENT_NAME: &str = "(the api)";

/// The target whose framework document the operations join, its framework's name, and the schema
/// names that document always holds, which a contract schema could never take.
#[derive(Debug, Clone, Copy)]
pub struct FrameworkDocument<'name> {
    /// The target's short name.
    pub target: &'name str,
    /// The framework's name, as messages read it.
    pub framework: &'name str,
    /// The schemas the framework's own document holds.
    pub owned_schemas: &'name [&'name str],
}

/// The `native_docs.json` of the kept operations `kept_operations`; `None`, with a refusal, when
/// the runner handed no document or the document lacks a kept operation or holds a component of
/// the framework's own name.
#[must_use]
pub fn native_docs_file(
    native_docs: Option<&NativeDocsDocument>,
    kept_operations: &[&str],
    framework_document: &FrameworkDocument<'_>,
    refusals: &mut Refusals,
) -> Option<GeneratedFile> {
    let at = IrLocation::root().below(&["artefacts", "nativeDocs"]);
    let target = framework_document.target;
    let Some(native_docs) = native_docs else {
        refusals.add(
            "artefacts.nativeDocs.document-missing",
            format!(
                "The runner handed the {target} target no seampact OpenAPI document, which 'nativeDocs: true' needs."
            ),
            &format!(
                "Update seampact-compiler to the release of seampact-{target}, whose binary writes the document."
            ),
            &at,
        );

        return None;
    };
    let found = operations_by_id(&native_docs.document);
    let missing: Vec<&str> = kept_operations
        .iter()
        .copied()
        .filter(|operation_id| !found.contains_key(*operation_id))
        .collect();

    if !missing.is_empty() {
        let name = native_docs
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(NO_DOCUMENT_NAME);

        refusals.add(
            "artefacts.nativeDocs.operation-missing",
            format!(
                "The seampact OpenAPI document '{name}' holds no operation '{}', which the entry generates.",
                missing.join("', '")
            ),
            "Set the entry's `document` to a document that holds every operation it generates, or switch 'nativeDocs' off.",
            &at,
        );

        return None;
    }

    let operations: Vec<&JsonValue> = kept_operations
        .iter()
        .filter_map(|operation_id| found.get(*operation_id))
        .collect();
    let empty = JsonObject::new();
    let components = native_docs
        .document
        .object_member(COMPONENTS)
        .unwrap_or(&empty);
    let reached = reached_components(&operations, components);

    if refuse_framework_clashes(&reached, framework_document, &at, refusals) {
        return None;
    }

    let mut content = JsonObject::new();
    let mut kept = JsonObject::new();

    for (operation_id, operation) in kept_operations.iter().zip(&operations) {
        kept.insert((*operation_id).to_owned(), (*operation).clone());
    }

    content.insert("operations".to_owned(), JsonValue::Object(kept));
    content.insert(COMPONENTS.to_owned(), JsonValue::Object(reached));

    Some(GeneratedFile {
        path: NATIVE_DOCS_FILE.to_owned(),
        contents: canonical_document(&JsonValue::Object(content)),
    })
}

// The framework's document owns these schemas, so a contract schema of the same name could never
// join it.
fn refuse_framework_clashes(
    reached: &JsonObject,
    framework_document: &FrameworkDocument<'_>,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> bool {
    let Some(schemas) = reached.object_member("schemas") else {
        return false;
    };
    let clashing: Vec<&str> = framework_document
        .owned_schemas
        .iter()
        .copied()
        .filter(|name| schemas.contains_key(name))
        .collect();
    let framework = framework_document.framework;

    for name in &clashing {
        refusals.add(
            "artefacts.nativeDocs.component-clash",
            format!(
                "The contract schema '{name}' has the name of a component {framework}'s own document holds, so 'nativeDocs' cannot add it."
            ),
            &format!(
                "Switch 'nativeDocs' off for this api, or rename the schema in the contract ({framework} owns the name '{name}', so its model cannot be renamed)."
            ),
            at,
        );
    }

    !clashing.is_empty()
}

// Each operation object of the document's `paths`, by its `operationId`, with its path and method.
fn operations_by_id(document: &JsonObject) -> IndexMap<String, JsonValue> {
    let mut found: IndexMap<String, JsonValue> = IndexMap::new();
    let Some(paths) = document.object_member("paths") else {
        return found;
    };

    for (path, item) in paths {
        let JsonValue::Object(item) = item else {
            continue;
        };

        for method in HTTP_METHODS {
            let Some(JsonValue::Object(operation)) = item.get(method) else {
                continue;
            };
            let Some(operation_id) = operation.text_member("operationId") else {
                continue;
            };

            found.insert(
                operation_id.to_owned(),
                JsonValue::object([
                    ("path", JsonValue::text(path)),
                    ("method", JsonValue::text(method)),
                    ("operation", JsonValue::Object(operation.clone())),
                ]),
            );
        }
    }

    found
}

/// The components the operations reach: each `$ref` into `#/components/`, followed through the
/// components it names, and each security scheme an operation's `security` names; by kind, then
/// name.
#[must_use]
pub fn reached_components(operations: &[&JsonValue], components: &JsonObject) -> JsonObject {
    let mut reached: BTreeMap<(String, String), &JsonValue> = BTreeMap::new();
    let mut pending: Vec<&JsonValue> = operations.to_vec();

    for native in operations {
        for scheme in security_scheme_names(native) {
            reach(
                components,
                SECURITY_SCHEMES,
                scheme,
                &mut reached,
                &mut pending,
            );
        }
    }

    while let Some(value) = pending.pop() {
        match value {
            JsonValue::Array(items) => pending.extend(items),
            JsonValue::Object(object) => {
                if let Some(reference) = object.text_member(REF)
                    && let Some(rest) = reference.strip_prefix(COMPONENT_REF_PREFIX)
                {
                    let (kind, name) = rest.split_once('/').unwrap_or((rest, ""));

                    reach(components, kind, name, &mut reached, &mut pending);
                }

                pending.extend(object.values());
            }
            JsonValue::Null | JsonValue::Bool(_) | JsonValue::Number(_) | JsonValue::String(_) => {}
        }
    }

    let mut kept = JsonObject::new();

    for ((kind, name), component) in reached {
        if let Some(JsonValue::Object(of_kind)) = kept.get_mut(&kind) {
            of_kind.insert(name, component.clone());

            continue;
        }

        kept.insert(
            kind,
            JsonValue::Object(JsonObject::from_members([(
                name.as_str(),
                component.clone(),
            )])),
        );
    }

    kept
}

// The security schemes named by the `security` requirements of a native operation.
fn security_scheme_names(native: &JsonValue) -> Vec<&str> {
    let JsonValue::Object(native) = native else {
        return Vec::new();
    };
    let Some(operation) = native.object_member("operation") else {
        return Vec::new();
    };

    operation
        .array_member(SECURITY)
        .iter()
        .filter_map(|requirement| match requirement {
            JsonValue::Object(requirement) => Some(requirement.keys().map(String::as_str)),
            _ => None,
        })
        .flatten()
        .collect()
}

fn reach<'doc>(
    components: &'doc JsonObject,
    kind: &str,
    name: &str,
    reached: &mut BTreeMap<(String, String), &'doc JsonValue>,
    pending: &mut Vec<&'doc JsonValue>,
) {
    let key = (kind.to_owned(), name.to_owned());

    if reached.contains_key(&key) {
        return;
    }

    let Some(component) = components
        .object_member(kind)
        .and_then(|named| named.get(name))
    else {
        return;
    };

    reached.insert(key, component);
    pending.push(component);
}
