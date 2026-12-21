//! The rules of relationships and the include parameter: the relationship's field and target, the
//! templates a format needs to render them, and the include parameter an operation carries.

use seampact_json::{JsonObject, JsonValue, is_text, items_of, js_text_of, object_of, text_of};

use super::json_members::entry;
use super::operation::OperationScope;
use super::violation::{IrInvariantId, Violations};

/// The slots that render relationships: a template writing one needs the relationship templates.
const RELATIONSHIP_SLOTS: [&str; 3] = ["relationships", "itemRelationships", "included"];

/// The derivation id of the include parameter.
const INCLUDE_DERIVATION: &str = "format.include";

/// The success shapes of a format, each read as a template.
const SUCCESS_SHAPES: [&str; 4] = ["item", "table", "list", "page"];

fn names_slot(value: Option<&JsonValue>) -> bool {
    text_of(value).is_some_and(|text| RELATIONSHIP_SLOTS.contains(&text))
}

// Whether a template, or any template inside it, writes a relationship slot.
fn template_writes_slot(template: Option<&JsonValue>) -> bool {
    let Some(node) = object_of(template) else {
        return false;
    };

    match text_of(node.get("kind")) {
        Some("slot") => names_slot(node.get("slot")),
        Some("text") => items_of(node.get("parts"))
            .iter()
            .any(|part| names_slot(object_of(Some(part)).and_then(|part| part.get("slot")))),
        Some("object") => {
            names_slot(node.get("merge"))
                || items_of(node.get("members")).iter().any(|member| {
                    let member = object_of(Some(member));
                    let name = object_of(member.and_then(|member| member.get("name")));

                    name.is_some_and(|name| names_slot(name.get("slot")))
                        || template_writes_slot(member.and_then(|member| member.get("value")))
                })
        }
        Some("array") => items_of(node.get("items"))
            .iter()
            .any(|item| template_writes_slot(Some(item))),
        Some("each" | "group") => {
            names_slot(node.get("of")) || template_writes_slot(node.get("as"))
        }
        _ => false,
    }
}

// Whether any template a shape holds, its body and its headers, writes a relationship slot.
fn shape_writes_slot(shape: Option<&JsonValue>) -> bool {
    let Some(shape) = object_of(shape) else {
        return false;
    };

    template_writes_slot(shape.get("body"))
        || items_of(shape.get("headers")).iter().any(|header| {
            template_writes_slot(object_of(Some(header)).and_then(|header| header.get("value")))
        })
}

// Whether a format's own templates write a relationship slot.
fn format_writes_relationship_slot(format: &JsonObject) -> bool {
    let success = object_of(format.get("success"));
    let in_success = SUCCESS_SHAPES
        .iter()
        .any(|name| shape_writes_slot(success.and_then(|success| success.get(name))));

    in_success || shape_writes_slot(format.get("error"))
}

/// A format whose own templates write a relationship slot has `identifier`, `relationship` and
/// `request.include`.
pub(super) fn check_relationship_templates(
    format: &JsonObject,
    pointer: &str,
    out: &mut Violations,
) {
    if !format_writes_relationship_slot(format) {
        return;
    }

    let request = object_of(format.get("request"));
    let has_include = request.is_some_and(|request| object_of(request.get("include")).is_some());
    let required = [
        ("identifier", format.contains_key("identifier")),
        ("relationship", format.contains_key("relationship")),
        ("request.include", has_include),
    ];

    for (key, present) in required {
        if !present {
            out.fail(
                IrInvariantId::FormatRelationshipTemplates,
                pointer,
                format!(
                    "A format whose templates write a relationship slot has '{key}', and the format '{}' has not.",
                    js_text_of(format.get("id"))
                ),
            );
        }
    }
}

// The schema id a type use refers to, `None` for any other type use.
fn item_reference(type_use: &JsonObject) -> Option<&str> {
    if !is_text(type_use.get("kind"), "ref") {
        return None;
    }

    text_of(type_use.get("schema"))
}

// The item schemas of the success responses that render the item or a page of it.
fn rendered_item_schemas(operation: &JsonObject) -> Vec<&str> {
    items_of(operation.get("responses"))
        .iter()
        .filter_map(|response| {
            let response = object_of(Some(response))?;
            let body = object_of(response.get("body"))?;

            if is_text(response.get("shape"), "item") {
                return item_reference(body);
            }

            if is_text(response.get("shape"), "page") && is_text(body.get("kind"), "array") {
                return item_reference(object_of(body.get("items"))?);
            }

            None
        })
        .collect()
}

// What a relationship's field must be: optional, a list of the target's item for `many`, nullable
// and the target's item otherwise. The problem as text, `None` when the field is right.
fn field_problem(property: &JsonObject, many: bool, target_schema: Option<&str>) -> Option<String> {
    if !matches!(property.get("optional"), Some(JsonValue::Bool(true))) {
        return Some("is not optional".to_owned());
    }

    let type_use = object_of(property.get("type"));
    let item = if many {
        if !type_use.is_some_and(|type_use| is_text(type_use.get("kind"), "array")) {
            return Some("is not a list".to_owned());
        }

        type_use.and_then(|type_use| object_of(type_use.get("items")))
    } else {
        if !matches!(property.get("nullable"), Some(JsonValue::Bool(true))) {
            return Some("is not nullable".to_owned());
        }

        type_use
    };
    let found = item.and_then(item_reference);

    if found == target_schema {
        return None;
    }

    Some(format!(
        "is typed as '{}', not as the target's item '{}'",
        found.unwrap_or("a type that is no schema reference"),
        target_schema.unwrap_or("?")
    ))
}

// The relationships of an operation's resource, with their position.
fn relationships_of(operation: &JsonObject) -> Vec<(usize, &JsonObject)> {
    let resource = object_of(operation.get("resource"));
    let relationships =
        resource.map_or(&[][..], |resource| items_of(resource.get("relationships")));

    relationships
        .iter()
        .enumerate()
        .filter_map(|(index, relationship)| Some((index, object_of(Some(relationship))?)))
        .collect()
}

/// Each relationship's field is an optional property of the item an operation renders, typed as
/// the relationship says.
pub(super) fn check_relationship_fields(
    operation: &JsonObject,
    pointer: &str,
    schema_entries: &JsonObject,
    out: &mut Violations,
) {
    let relationships = relationships_of(operation);

    for item_schema in rendered_item_schemas(operation) {
        let properties = object_of(schema_entries.get(item_schema))
            .map_or(&[][..], |schema| items_of(schema.get("properties")));

        for (index, relationship) in &relationships {
            let name = js_text_of(relationship.get("name"));
            let field = js_text_of(relationship.get("field"));
            let many = matches!(relationship.get("many"), Some(JsonValue::Bool(true)));
            let target_schema = object_of(relationship.get("target"))
                .and_then(|target| object_of(target.get("item")))
                .and_then(item_reference);
            let property = properties
                .iter()
                .filter_map(|property| object_of(Some(property)))
                .find(|property| is_text(property.get("name"), &field));
            let at = format!("{pointer}/resource/relationships/{index}");
            let Some(property) = property else {
                out.fail(
                    IrInvariantId::RelationshipField,
                    &at,
                    format!(
                        "The relationship '{name}' reads the field '{field}', which '{item_schema}' lacks."
                    ),
                );

                continue;
            };

            if let Some(problem) = field_problem(property, many, target_schema) {
                out.fail(
                    IrInvariantId::RelationshipField,
                    &at,
                    format!("The field '{field}' of the relationship '{name}' {problem}."),
                );
            }
        }
    }
}

// Whether the item schema of a relationship target has a property named like its id property;
// `None` when the item is no reference to a schema of the document.
fn target_item_has_id(target: &JsonObject, schema_entries: &JsonObject) -> Option<bool> {
    let schema = item_reference(object_of(target.get("item"))?)?;
    let schema = object_of(schema_entries.get(schema))?;
    let id_property = text_of(target.get("idProperty"))?;

    Some(items_of(schema.get("properties")).iter().any(|property| {
        object_of(Some(property)).is_some_and(|property| is_text(property.get("name"), id_property))
    }))
}

// The resource of the first operation of the document that belongs to a collection value.
fn resource_of_type<'doc>(
    operations: &'doc [JsonValue],
    collection: Option<&str>,
) -> Option<&'doc JsonObject> {
    operations.iter().find_map(|operation| {
        let resource = object_of(object_of(Some(operation))?.get("resource"))?;

        text_of(resource.get("type")).filter(|found| Some(*found) == collection)?;

        Some(resource)
    })
}

/// A relationship's target is self-consistent and matches the api's resource of that type.
pub(super) fn check_relationship_targets(
    operation: &JsonObject,
    pointer: &str,
    scope: &OperationScope<'_>,
    schema_entries: &JsonObject,
    out: &mut Violations,
) {
    for (index, relationship) in relationships_of(operation) {
        let Some(target) = object_of(relationship.get("target")) else {
            continue;
        };
        let at = format!("{pointer}/resource/relationships/{index}/target");
        let name = js_text_of(relationship.get("name"));

        if target_item_has_id(target, schema_entries) == Some(false) {
            out.fail(
                IrInvariantId::RelationshipTarget,
                &at,
                format!(
                    "The item of the target of '{name}' has no property '{}'.",
                    js_text_of(target.get("idProperty"))
                ),
            );
        }

        let Some(resource) = resource_of_type(scope.operations, text_of(target.get("type"))) else {
            continue;
        };

        for member in ["idParam", "idProperty"] {
            let known = resource.get(member);

            if known.is_some() && known != target.get(member) {
                out.fail(
                    IrInvariantId::RelationshipTarget,
                    &at,
                    format!(
                        "The target of '{name}' has the {member} '{}', and the api's resource '{}' has '{}'.",
                        js_text_of(target.get(member)),
                        js_text_of(target.get("type")),
                        js_text_of(known)
                    ),
                );
            }
        }
    }
}

// The query parameters of an operation that are derived from the include role.
fn derived_include_parameters(operation: &JsonObject) -> Vec<&JsonObject> {
    let query =
        object_of(operation.get("params")).map_or(&[][..], |params| items_of(params.get("query")));

    query
        .iter()
        .filter_map(|param| object_of(Some(param)))
        .filter(|param| {
            let derived = object_of(param.get("derivedFrom"));

            derived.is_some_and(|derived| is_text(derived.get("derivation"), INCLUDE_DERIVATION))
        })
        .collect()
}

/// An operation with `include` has a format that declares the role and the relationship templates,
/// a resource with relationships and the derived parameter, and no other operation has one.
pub(super) fn check_operation_include(
    operation: &JsonObject,
    pointer: &str,
    scope: &OperationScope<'_>,
    out: &mut Violations,
) {
    let derived = derived_include_parameters(operation);
    let Some(include) = object_of(operation.get("include")) else {
        for param in derived {
            out.fail(
                IrInvariantId::OperationInclude,
                pointer,
                format!(
                    "The parameter '{}' is derived from the include role, and the operation has no 'include'.",
                    js_text_of(param.get("name"))
                ),
            );
        }

        return;
    };
    let format = object_of(entry(scope.formats, operation.get("format")));
    let role = format
        .and_then(|format| object_of(format.get("request")))
        .and_then(|request| object_of(request.get("include")));
    let format_id = js_text_of(operation.get("format"));
    let at = format!("{pointer}/include");

    if format.is_some() && role.is_none() {
        out.fail(
            IrInvariantId::OperationInclude,
            &at,
            format!("The format '{format_id}' of an operation with 'include' declares 'request.include'."),
        );
    }

    for key in ["identifier", "relationship"] {
        if format.is_some_and(|format| !format.contains_key(key)) {
            out.fail(
                IrInvariantId::OperationInclude,
                &at,
                format!("The format '{format_id}' of an operation with 'include' has '{key}'."),
            );
        }
    }

    if relationships_of(operation).is_empty() {
        out.fail(
            IrInvariantId::OperationInclude,
            &at,
            "An operation with 'include' has a resource with relationships.".to_owned(),
        );
    }

    let named = derived
        .iter()
        .any(|param| param.get("name") == include.get("param"));
    let role_name = role.and_then(|role| role.get("name"));

    if !named || (role_name.is_some() && role_name != include.get("param")) {
        out.fail(
            IrInvariantId::OperationInclude,
            &at,
            "The 'include' parameter is the include role's name and a query parameter derived from it."
                .to_owned(),
        );
    }
}
