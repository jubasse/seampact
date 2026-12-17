//! The optional `abstract class <Collection>JsonApiResource` of each collection whose records
//! `@seampact/pack-jsonapi` renders: a Laravel `JsonApiResource` with the record's attributes,
//! the collection's type and id, and no relationship, so an app resource extends it and the
//! boundary reads its attributes and id like a plain record's.

use indexmap::IndexMap;
use seampact_code_model::{
    ApiDeclaration, ArrayEntry, ArrayLayout, Declaration, DeclarationRole, Expression, Field,
    Member, Modifier, OperationPart, PHP, PHP_LARAVEL, PhpClassFile, Statement, TypeUse,
    Visibility, class_declaration, doc_lines, dumped, function_call, identifier_of, member_of,
    method, parameter, short_name_of, split_wire_name, this_member, variable,
};
use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, Operation, Schema, TypeUse as IrTypeUse};
use seampact_naming::Role;
use seampact_plan::server_forms::KeptForms;
use seampact_target::TargetFailure;

use crate::php::names::LaravelNames;
use crate::target::{JSONAPI_PACK_NAME, is_from_pack};

const JSON_API_RESOURCE: &str = "Illuminate\\Http\\Resources\\JsonApi\\JsonApiResource";
const REQUEST: &str = "Illuminate\\Http\\Request";
const CLASS_SUFFIX: &str = "JsonApiResource";
const RECORD_METHOD: &str = "seampactRecord";
const REQUEST_PARAMETER: &str = "request";
const STD_CLASS: &str = "\\stdClass";

/// A collection whose records the pack renders, with what its resource class is written from.
#[derive(Debug, Clone)]
pub(crate) struct JsonApiCollection {
    /// The collection's type, as `$collection` writes it.
    pub resource_type: String,
    /// The schema of its records.
    pub schema_id: String,
    /// The record's id property, a wire name.
    pub id_property: String,
    /// The wire names of the record's other properties.
    pub attributes: Vec<String>,
    /// The operations whose record or page the resource may stand for.
    pub operations: Vec<String>,
    /// The identifier the resource class is named by, before its suffix.
    pub identifier: String,
}

impl JsonApiCollection {
    /// The short class name of the collection's resource.
    pub(crate) fn class_name(&self) -> String {
        format!("{}{CLASS_SUFFIX}", self.identifier)
    }
}

/// The collections of the kept operations whose format comes from the JSON:API pack.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a collection name the naming rules cannot write.
pub(crate) fn json_api_collections(
    ir: &ContractIr,
    kept: &KeptForms,
) -> Result<Vec<JsonApiCollection>, TargetFailure> {
    let mut collections: IndexMap<String, JsonApiCollection> = IndexMap::new();

    for kept_operation in &kept.operations {
        let Some(operation) = ir.operations.get(kept_operation.index) else {
            continue;
        };

        if !rendered_by_pack(ir, operation) {
            continue;
        }

        let Some(resource) = &operation.resource else {
            continue;
        };
        let (Some(id_property), Some(schema_id)) =
            (&resource.id_property, record_schema_of(operation))
        else {
            continue;
        };

        if let Some(known) = collections.get_mut(&resource.r#type) {
            known.operations.push(operation.id.to_string());

            continue;
        }

        let Some(attributes) = attributes_of(ir, schema_id, id_property) else {
            continue;
        };

        collections.insert(
            resource.r#type.clone(),
            JsonApiCollection {
                resource_type: resource.r#type.clone(),
                schema_id: schema_id.to_owned(),
                id_property: id_property.clone(),
                attributes,
                operations: vec![operation.id.to_string()],
                identifier: identifier_of(
                    &PHP,
                    &split_wire_name(&resource.r#type)?,
                    Role::Schema,
                    None,
                )?,
            },
        );
    }

    Ok(collections.into_values().collect())
}

fn rendered_by_pack(ir: &ContractIr, operation: &Operation) -> bool {
    ir.formats
        .get(operation.format.as_str())
        .is_some_and(|format| is_from_pack(&format.origin, JSONAPI_PACK_NAME))
}

// The schema of the record an operation answers, the first reference its responses hold.
fn record_schema_of(operation: &Operation) -> Option<&str> {
    operation
        .responses
        .iter()
        .find_map(|response| match &response.body {
            Some(IrTypeUse::Ref(reference)) => Some(reference.schema.as_str()),
            _ => None,
        })
}

fn attributes_of(ir: &ContractIr, schema_id: &str, id_property: &str) -> Option<Vec<String>> {
    let Some(Schema::Object(object)) = ir.schemas.get(schema_id) else {
        return None;
    };

    Some(
        object
            .properties
            .iter()
            .filter(|property| property.name != id_property)
            .map(|property| property.name.clone())
            .collect(),
    )
}

/// The resource class of a collection.
pub(crate) fn json_api_resource_declaration(
    collection: &JsonApiCollection,
    class_name: &str,
) -> (PhpClassFile, Declaration) {
    let mut file = PhpClassFile::new(&PHP_LARAVEL, class_name);
    let base = TypeUse::named(&file.type_name(JSON_API_RESOURCE));
    let request = TypeUse::named(&file.type_name(REQUEST));
    let id_property = this_resource_member(&collection.id_property);
    let doc = format!(
        "The JSON:API resource of the '{}' collection: its attributes, type and id, and no relationship.\nAn app resource extends it with its own model and may override any method.\n\n@template TResource",
        collection.resource_type
    );
    let mut declaration =
        class_declaration(file.short_name(), doc_lines(&doc), vec![Modifier::Abstract]);

    declaration.extends.push(base);
    declaration.members.push(Member::Field(public_list(
        "attributes",
        collection.attributes.iter().map(String::as_str),
    )));
    declaration.members.push(Member::Field(public_list(
        "relationships",
        std::iter::empty(),
    )));
    declaration.members.push(Member::Field(Field {
        name: "usesRequestQueryString".to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: Some(Visibility::Protected),
        modifiers: Vec::new(),
        type_use: Some(TypeUse::named("bool")),
        default: Some(Expression::Boolean(false)),
    }));
    declaration.members.push(Member::Method(method(
        "toType",
        Visibility::Public,
        Vec::new(),
        vec![parameter(REQUEST_PARAMETER, Some(request.clone()))],
        Some(TypeUse::named("string")),
        Some(vec![Statement::Return(Some(dumped(
            &collection.resource_type,
        )))]),
    )));
    declaration.members.push(Member::Method(method(
        "toId",
        Visibility::Public,
        Vec::new(),
        vec![parameter(REQUEST_PARAMETER, Some(request))],
        None,
        Some(vec![Statement::Return(Some(id_property))]),
    )));
    declaration
        .members
        .push(Member::Method(record_method(collection)));

    (file, declaration)
}

// `$this->resource->name`.
fn this_resource_member(name: &str) -> Expression {
    member_of(this_member("resource"), name)
}

fn public_list<'name>(name: &str, values: impl Iterator<Item = &'name str>) -> Field {
    let entries = values
        .map(|value| ArrayEntry::listed(dumped(value)))
        .collect();

    Field {
        name: name.to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: Some(Visibility::Public),
        modifiers: Vec::new(),
        type_use: None,
        default: Some(Expression::Array {
            layout: ArrayLayout::Wrapped,
            entries,
        }),
    }
}

// The record as the boundary reads it: the resolved attributes and the id, by wire name.
fn record_method(collection: &JsonApiCollection) -> seampact_code_model::Method {
    let resolved = variable("resolved");
    let data = Expression::Index {
        target: Box::new(seampact_code_model::call_on(
            seampact_code_model::call_on(
                Expression::This,
                "ignoreFieldsAndIncludesInQueryString",
                Vec::new(),
            ),
            "resolve",
            Vec::new(),
        )),
        index: Box::new(dumped("data")),
    };
    let attributes = Expression::Coalesce {
        value: Box::new(Expression::Index {
            target: Box::new(resolved.clone()),
            index: Box::new(dumped("attributes")),
        }),
        fallback: Box::new(Expression::New {
            class: STD_CLASS.to_owned(),
            arguments: Vec::new(),
        }),
    };
    let record = Expression::Array {
        layout: ArrayLayout::Inline,
        entries: vec![
            ArrayEntry::listed(Expression::Spread(Box::new(function_call(
                "get_object_vars",
                vec![attributes],
            )))),
            ArrayEntry::keyed(
                dumped(&collection.id_property),
                Expression::Index {
                    target: Box::new(resolved),
                    index: Box::new(dumped("id")),
                },
            ),
        ],
    };

    method(
        RECORD_METHOD,
        Visibility::Public,
        doc_lines(
            "The record the boundary writes: the resolved attributes and the id, by wire name.",
        ),
        Vec::new(),
        Some(TypeUse::named("array")),
        Some(vec![
            Statement::Assign {
                target: variable("resolved"),
                value: data,
            },
            Statement::BlankLine,
            Statement::Return(Some(record)),
        ]),
    )
}

/// Makes the record types the collection's operations answer take the collection's resource too:
/// a response's `body`, and the `items` of a page.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a schema with no class.
pub(crate) fn accept_resources(
    declarations: &mut [ApiDeclaration],
    names: &LaravelNames,
) -> Result<(), TargetFailure> {
    for ApiDeclaration {
        role, declaration, ..
    } in declarations
    {
        let DeclarationRole::OperationPart {
            operation,
            part: OperationPart::Response(_) | OperationPart::Page,
        } = role
        else {
            continue;
        };
        let Some((collection, resource_class)) =
            names.json_api_resources().iter().find(|(collection, _)| {
                collection
                    .operations
                    .iter()
                    .any(|id| id == operation.as_str())
            })
        else {
            continue;
        };
        let record_class = names
            .layout
            .schema_class(&collection.schema_id)
            .ok_or_else(|| {
                InternalError::new(format!(
                    "The schema '{}' has no class.",
                    collection.schema_id
                ))
            })?;
        let record = short_name_of(&PHP_LARAVEL, record_class);
        let resource = short_name_of(&PHP_LARAVEL, resource_class);

        widen_members(declaration, record, resource);
    }

    Ok(())
}

// `Note` becomes `Note|NotesJsonApiResource` in the constructor's parameter types and `list<Note>`
// in its doc.
fn widen_members(declaration: &mut Declaration, record: &str, resource: &str) {
    let widened = format!("{record}|{resource}");

    for member in &mut declaration.members {
        let Member::Method(constructor) = member else {
            continue;
        };

        for line in &mut constructor.doc {
            *line = line.replace(&format!("list<{record}>"), &format!("list<{widened}>"));
        }

        for parameter in &mut constructor.parameters {
            if parameter.type_use == Some(TypeUse::named(record)) {
                parameter.type_use = Some(TypeUse::named(&widened));
            }
        }
    }
}
