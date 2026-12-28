//! The optional `abstract class <Collection>JsonApiResource` of each collection whose records
//! `@seampact/pack-jsonapi` renders: a Laravel `JsonApiResource` with the record's attributes,
//! the collection's type and id and its relationships, so an app resource extends it and the
//! boundary reads its attributes, id and related records like a plain record's.

use indexmap::IndexMap;
use seampact_code_model::{
    ApiDeclaration, ArrayEntry, ArrayLayout, Declaration, DeclarationRole, Expression, Field,
    LogicalOperator, Member, Modifier, OperationPart, PHP, PHP_LARAVEL, PHP_TYPES, PhpClassFile,
    Statement, TypeUse, Visibility, call_on, class_constant, class_declaration, doc_lines, dumped,
    function_call, identifier_of, member_of, method, parameter, short_name_of, split_wire_name,
    this_member, variable,
};
use seampact_diagnostics::InternalError;
use seampact_ir::{
    ContractIr, Operation, RelationshipTarget, ScalarType, Schema, TypeUse as IrTypeUse,
};
use seampact_naming::Role;
use seampact_plan::server_forms::KeptForms;
use seampact_target::TargetFailure;

use crate::php::names::LaravelNames;
use crate::target::{JSONAPI_PACK_NAME, is_from_pack};

const JSON_API_RESOURCE: &str = "Illuminate\\Http\\Resources\\JsonApi\\JsonApiResource";
const REQUEST: &str = "Illuminate\\Http\\Request";
const CLASS_SUFFIX: &str = "JsonApiResource";
const MODEL: &str = "Illuminate\\Database\\Eloquent\\Model";
const RECORD_METHOD: &str = "seampactRecord";
const RELATED_METHOD: &str = "seampactRelated";
const REQUEST_PARAMETER: &str = "request";
const STD_CLASS: &str = "\\stdClass";
const ATTRIBUTES_DOC: &str = "@var list<string>";
const RESOLVED_DOC: &str = "@var array{id: string, attributes?: object} $resolved";

/// A collection whose records the pack renders, with what its resource class is written from.
#[derive(Debug, Clone)]
pub(crate) struct JsonApiCollection {
    /// The collection's type, as `$collection` writes it.
    pub resource_type: String,
    /// The schema of its records.
    pub schema_id: String,
    /// The record's id property, a wire name.
    pub id_property: String,
    /// What the contract says the resource holds under that property.
    pub held_id: HeldId,
    /// The wire names of the record's other properties, the relationship fields left out.
    pub attributes: Vec<String>,
    /// The relationships of the collection, in name order.
    pub relationships: Vec<JsonApiRelationship>,
    /// The operations whose record or page the resource may stand for; none for a collection
    /// that only a relationship points to.
    pub operations: Vec<String>,
    /// The identifier the resource class is named by, before its suffix.
    pub identifier: String,
}

/// The id a resource holds, as `toId` reads it, with its `PHPDoc` type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HeldId {
    /// A string id, which `toId` answers as held.
    Text(String),
    /// Any other id, which `toId` writes as a string; a null stays null, so Laravel falls back to
    /// the model's key.
    Converted(String),
}

/// One relationship of a collection, as its resource class lists it.
#[derive(Debug, Clone)]
pub(crate) struct JsonApiRelationship {
    /// The relationship's name, the member of `$relationships` and of the include parameter.
    pub name: String,
    /// The item property that carries the related records, a wire name.
    pub field: String,
    /// Whether the relationship is to-many.
    pub many: bool,
    /// The collection it points to.
    pub target: RelationshipTarget,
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

        let Some(collection) = collection_of(
            ir,
            &resource.r#type,
            (schema_id, id_property),
            vec![operation.id.to_string()],
        )?
        else {
            continue;
        };

        collections.insert(resource.r#type.clone(), collection);
    }

    add_relationship_targets(ir, &mut collections)?;

    Ok(collections.into_values().collect())
}

// A collection no kept operation of the pack names still gets its class, for the `$relationships`
// of the collections that point to it, and so on down the relationships it has itself.
fn add_relationship_targets(
    ir: &ContractIr,
    collections: &mut IndexMap<String, JsonApiCollection>,
) -> Result<(), TargetFailure> {
    let mut next = 0;

    while let Some((_, collection)) = collections.get_index(next) {
        let targets: Vec<RelationshipTarget> = collection
            .relationships
            .iter()
            .map(|relationship| relationship.target.clone())
            .collect();

        for target in targets {
            if collections.contains_key(&target.r#type) {
                continue;
            }

            let collection = target_collection(ir, &target)?;

            collections.insert(target.r#type.clone(), collection);
        }

        next += 1;
    }

    Ok(())
}

fn target_collection(
    ir: &ContractIr,
    target: &RelationshipTarget,
) -> Result<JsonApiCollection, TargetFailure> {
    let IrTypeUse::Ref(reference) = &target.item else {
        return Err(InternalError::new(format!(
            "The item of the relationship target '{}' is no schema reference.",
            target.r#type
        ))
        .into());
    };

    collection_of(
        ir,
        &target.r#type,
        (reference.schema.as_str(), &target.id_property),
        Vec::new(),
    )?
    .ok_or_else(|| {
        InternalError::new(format!(
            "The item of the relationship target '{}' is no object schema.",
            target.r#type
        ))
        .into()
    })
}

// `record` is the schema of the collection's records and the id property of the resource.
fn collection_of(
    ir: &ContractIr,
    resource_type: &str,
    record: (&str, &str),
    operations: Vec<String>,
) -> Result<Option<JsonApiCollection>, TargetFailure> {
    let (schema_id, id_property) = record;
    let relationships = relationships_of(ir, resource_type);
    let relationship_fields: Vec<&str> = relationships
        .iter()
        .map(|relationship| relationship.field.as_str())
        .collect();
    let Some(attributes) = attributes_of(ir, schema_id, id_property, &relationship_fields) else {
        return Ok(None);
    };

    Ok(Some(JsonApiCollection {
        resource_type: resource_type.to_owned(),
        schema_id: schema_id.to_owned(),
        id_property: id_property.to_owned(),
        held_id: held_id_of(ir, schema_id, id_property),
        attributes,
        relationships,
        operations,
        identifier: identifier_of(&PHP, &split_wire_name(resource_type)?, Role::Schema, None)?,
    }))
}

// An id the record schema does not declare as a string or an integer scalar may be either.
fn held_id_of(ir: &ContractIr, schema_id: &str, id_property: &str) -> HeldId {
    let property = match ir.schemas.get(schema_id) {
        Some(Schema::Object(object)) => object
            .properties
            .iter()
            .find(|property| property.name == id_property),
        _ => None,
    };
    let scalar = property.and_then(|property| match &property.r#type {
        IrTypeUse::Scalar(scalar) => Some((&scalar.r#type, property.nullable)),
        _ => None,
    });
    let (string, integer) = (PHP_TYPES.string, PHP_TYPES.integer);

    match scalar {
        Some((ScalarType::String, false)) => HeldId::Text(string.to_owned()),
        Some((ScalarType::String, true)) => HeldId::Text(format!("{string}|null")),
        Some((ScalarType::Integer, _)) => HeldId::Converted(format!("{integer}|null")),
        _ => HeldId::Converted(format!("{integer}|{string}|null")),
    }
}

// The relationships every operation of the collection carries, read from the first that has any.
fn relationships_of(ir: &ContractIr, resource_type: &str) -> Vec<JsonApiRelationship> {
    ir.operations
        .iter()
        .filter_map(|operation| operation.resource.as_ref())
        .filter(|resource| resource.r#type == resource_type)
        .find_map(|resource| resource.relationships.as_ref())
        .map(|relationships| {
            relationships
                .iter()
                .map(|relationship| JsonApiRelationship {
                    name: relationship.name.clone(),
                    field: relationship.field.clone(),
                    many: relationship.many,
                    target: relationship.target.clone(),
                })
                .collect()
        })
        .unwrap_or_default()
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

fn attributes_of(
    ir: &ContractIr,
    schema_id: &str,
    id_property: &str,
    relationship_fields: &[&str],
) -> Option<Vec<String>> {
    let Some(Schema::Object(object)) = ir.schemas.get(schema_id) else {
        return None;
    };

    Some(
        object
            .properties
            .iter()
            .filter(|property| property.name != id_property)
            .filter(|property| !relationship_fields.contains(&property.name.as_str()))
            .map(|property| property.name.clone())
            .collect(),
    )
}

/// The resource class of a collection.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a relationship target whose resource class was not claimed.
pub(crate) fn json_api_resource_declaration(
    collection: &JsonApiCollection,
    class_name: &str,
    names: &LaravelNames,
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let mut file = PhpClassFile::new(&PHP_LARAVEL, class_name);
    let base_name = file.type_name(JSON_API_RESOURCE);
    let base = TypeUse::named(&base_name);
    let request = TypeUse::named(&file.type_name(REQUEST));
    let relationships_doc = if collection.relationships.is_empty() {
        "and no relationship"
    } else {
        "and its relationships"
    };
    let doc = format!(
        "The JSON:API resource of the '{}' collection: its attributes, type and id, {relationships_doc}.\nAn app resource extends it with its own model and may override any method.\n\n@template TResource of object\n@property TResource $resource",
        collection.resource_type
    );
    let mut declaration =
        class_declaration(file.short_name(), doc_lines(&doc), vec![Modifier::Abstract]);

    declaration.extends.push(base);
    declaration.members.push(Member::Field(public_array(
        "attributes",
        ATTRIBUTES_DOC.to_owned(),
        collection
            .attributes
            .iter()
            .map(|attribute| ArrayEntry::listed(dumped(attribute)))
            .collect(),
    )));
    let relationships_type = format!("@var array<string, class-string<{base_name}>>");

    declaration.members.push(Member::Field(public_array(
        "relationships",
        relationships_type,
        relationship_classes(collection, names, &mut file)?,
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
        Some(id_statements(collection)),
    )));
    declaration
        .members
        .push(Member::Method(record_method(collection)));

    if !collection.relationships.is_empty() {
        declaration
            .members
            .push(Member::Method(related_method(&mut file)));
    }

    Ok((file, declaration))
}

// `'tags' => TagsJsonApiResource::class`: each relationship name with the resource class of its
// target.
fn relationship_classes(
    collection: &JsonApiCollection,
    names: &LaravelNames,
    file: &mut PhpClassFile,
) -> Result<Vec<ArrayEntry>, TargetFailure> {
    collection
        .relationships
        .iter()
        .map(|relationship| {
            let target_class = names.json_api_resource_class(&relationship.target.r#type)?;
            let written = file.name(target_class);

            Ok(ArrayEntry::keyed(
                dumped(&relationship.name),
                class_constant(&written),
            ))
        })
        .collect()
}

// `$held = $this->resource;` typed by the contract, since Laravel types the resource `mixed`.
fn id_statements(collection: &JsonApiCollection) -> Vec<Statement> {
    let held = variable("held");
    let id = member_of(held.clone(), &collection.id_property);
    let (doc_type, answer) = match &collection.held_id {
        HeldId::Text(doc_type) => (doc_type, id),
        HeldId::Converted(doc_type) => (
            doc_type,
            Expression::Conditional {
                condition: Box::new(Expression::IsNull(Box::new(id.clone()))),
                then: Box::new(Expression::Null),
                otherwise: Box::new(function_call("strval", vec![id])),
            },
        ),
    };

    vec![
        Statement::DocComment(format!(
            "@var object{{{}: {doc_type}}} $held",
            collection.id_property
        )),
        Statement::Assign {
            target: held,
            value: this_member("resource"),
        },
        Statement::BlankLine,
        Statement::Return(Some(answer)),
    ]
}

fn public_array(name: &str, type_doc: String, entries: Vec<ArrayEntry>) -> Field {
    Field {
        name: name.to_owned(),
        doc: vec![type_doc],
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

// The record as the boundary reads it: the resolved attributes, the id and the related records
// the resource holds, by wire name.
fn record_method(collection: &JsonApiCollection) -> seampact_code_model::Method {
    let resolved = variable("resolved");
    let data = Expression::Index {
        target: Box::new(call_on(
            call_on(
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
    let mut entries = vec![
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
    ];

    entries.extend(collection.relationships.iter().map(|relationship| {
        ArrayEntry::listed(Expression::Spread(Box::new(call_on(
            Expression::This,
            RELATED_METHOD,
            vec![
                dumped(&relationship.name),
                dumped(&relationship.field),
                Expression::Boolean(relationship.many),
            ],
        ))))
    }));

    let (layout, held_parts) = if collection.relationships.is_empty() {
        (ArrayLayout::Inline, "the resolved attributes and the id")
    } else {
        (
            ArrayLayout::OnePerLine,
            "the resolved attributes, the id and the related records the resource holds",
        )
    };
    let record_doc = format!(
        "The record the boundary writes: {held_parts}, by wire name.\n\n@return array<array-key, mixed>"
    );

    method(
        RECORD_METHOD,
        Visibility::Public,
        doc_lines(&record_doc),
        Vec::new(),
        Some(TypeUse::named("array")),
        Some(vec![
            // What Laravel's `JsonApiResource` puts under `data`, which it types `array` alone.
            Statement::DocComment(RESOLVED_DOC.to_owned()),
            Statement::Assign {
                target: variable("resolved"),
                value: data,
            },
            Statement::BlankLine,
            Statement::Return(Some(Expression::Array { layout, entries })),
        ]),
    )
}

// The related records of one relationship, as the handler gave them: a to-many as a list, a to-one
// as a record or null, and nothing when the resource does not hold the relationship (an Eloquent
// relation not loaded is not held, so no query runs for a relationship nobody asked for).
fn related_method(file: &mut PhpClassFile) -> seampact_code_model::Method {
    let model = file.name(MODEL);
    let name = variable("name");
    let held = variable("held");
    let related = variable("related");
    let resource = this_member("resource");
    let held_values = Expression::Conditional {
        condition: Box::new(Expression::InstanceOf {
            value: Box::new(resource.clone()),
            class: model,
        }),
        then: Box::new(call_on(resource.clone(), "getRelations", Vec::new())),
        otherwise: Box::new(function_call("get_object_vars", vec![resource])),
    };
    let under_field = |value: Expression| {
        Statement::Return(Some(Expression::Array {
            layout: ArrayLayout::Inline,
            entries: vec![ArrayEntry::keyed(variable("field"), value)],
        }))
    };

    method(
        RELATED_METHOD,
        Visibility::Protected,
        doc_lines(
            "The related record(s) the resource holds for a relationship, under its field, as given: a list for a to-many; nothing when it holds none.\n\n@return array<string, mixed>",
        ),
        vec![
            parameter("name", Some(TypeUse::named("string"))),
            parameter("field", Some(TypeUse::named("string"))),
            parameter("many", Some(TypeUse::named("bool"))),
        ],
        Some(TypeUse::named("array")),
        Some(vec![
            Statement::Assign {
                target: held.clone(),
                value: held_values,
            },
            Statement::BlankLine,
            Statement::If {
                condition: Expression::Not(Box::new(function_call(
                    "array_key_exists",
                    vec![name.clone(), held.clone()],
                ))),
                then: vec![Statement::Return(Some(Expression::Array {
                    layout: ArrayLayout::Inline,
                    entries: Vec::new(),
                }))],
                otherwise: Vec::new(),
            },
            Statement::BlankLine,
            Statement::Assign {
                target: related.clone(),
                value: Expression::Index {
                    target: Box::new(held),
                    index: Box::new(name),
                },
            },
            Statement::BlankLine,
            Statement::If {
                condition: Expression::Logical {
                    operator: LogicalOperator::Or,
                    operands: vec![
                        Expression::Not(Box::new(variable("many"))),
                        Expression::IsNull(Box::new(related.clone())),
                    ],
                },
                then: vec![under_field(related.clone())],
                otherwise: Vec::new(),
            },
            Statement::BlankLine,
            // A to-many holds its records, which the contract makes objects.
            Statement::DocComment("@var iterable<object> $related".to_owned()),
            under_field(function_call(
                "iterator_to_array",
                vec![related, Expression::Boolean(false)],
            )),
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
// in its doc, where the resource takes any model (`<*>`).
fn widen_members(declaration: &mut Declaration, record: &str, resource: &str) {
    let widened = format!("{record}|{resource}");
    let documented = format!("{widened}<*>");

    for member in &mut declaration.members {
        let Member::Method(constructor) = member else {
            continue;
        };

        for line in &mut constructor.doc {
            *line = line.replace(&format!("list<{record}>"), &format!("list<{documented}>"));
        }

        for parameter in &mut constructor.parameters {
            if parameter.type_use == Some(TypeUse::named(record)) {
                parameter.type_use = Some(TypeUse::named(&widened));
                constructor
                    .doc
                    .push(format!("@param {documented} ${}", parameter.name));
            }
        }
    }
}
