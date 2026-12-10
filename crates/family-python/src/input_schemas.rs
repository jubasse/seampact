//! The parameter parts of each operation's input, as object schemas the Pydantic emitter writes
//! beside the api's own: `<Op>Path`, `<Op>Query` and `<Op>Headers` hold the parameters the handler
//! reads, and `<Op>Proofs` the body's rule proofs.

use indexmap::IndexMap;
use seampact_ir::{
    ContractIr, Direction, Docs, IrMap, Layer, Name, NameRole, ObjectSchema, Operation, Origin,
    Param, Property, Schema, SchemaId, TypeUse,
};
use seampact_plan::server_forms::handler_headers;

use crate::operation_layout::OperationTypesLayout;
use crate::python_names::ApiNames;

/// The parameter parts of an input, by the name of the member that holds each and the role of the
/// class that carries it.
pub const INPUT_PARTS: [(&str, NameRole); 3] = [
    ("path", NameRole::Path),
    ("query", NameRole::Query),
    ("headers", NameRole::Headers),
];

/// The part of the rule proofs of a body.
pub const PROOFS_PART: &str = "proofs";

/// The id of the schema holding `part` of operation `operation_id`; it cannot be the id of a
/// declared schema.
#[must_use]
pub fn input_schema_id(operation_id: &str, part: &str) -> String {
    format!("{operation_id}.{part}")
}

/// A copy of `ir` whose schemas also hold each kept operation's parameter parts and rule proofs.
#[must_use]
pub fn with_input_schemas(ir: &ContractIr, layout: &OperationTypesLayout) -> ContractIr {
    let mut schemas: IrMap<SchemaId, Schema> = ir.schemas.clone();

    for (index, operation) in ir.operations.iter().enumerate() {
        if !layout.operations.contains_key(operation.id.as_str()) {
            continue;
        }

        let origin = Origin {
            api: None,
            layer: Layer::Api,
            pointer: format!("/operations/{index}"),
        };

        for (part, role) in INPUT_PARTS {
            let params = part_params(operation, &role);

            if params.is_empty() {
                continue;
            }

            let part_id = input_schema_id(operation.id.as_str(), part);
            let members: Vec<Property> = params
                .iter()
                .map(|param| param_member(param, &origin))
                .collect();

            schemas.insert(
                SchemaId::new(part_id.clone()),
                Schema::Object(object(&part_id, operation, role, members, &origin)),
            );
        }

        if let Some(proofs) = proofs_object(operation, &origin) {
            schemas.insert(proofs.id.clone(), Schema::Object(proofs));
        }
    }

    ContractIr {
        schemas,
        ..ir.clone()
    }
}

/// The `<Op>Proofs` class of each kept operation whose body carries rule proofs.
#[must_use]
pub fn proof_models(layout: &OperationTypesLayout, names: &ApiNames) -> IndexMap<String, String> {
    layout
        .operations
        .keys()
        .filter_map(|operation_id| {
            let class = names
                .schema_classes
                .get(&input_schema_id(operation_id, PROOFS_PART))?;

            Some((operation_id.clone(), class.clone()))
        })
        .collect()
}

// `<Op>Proofs`: every proof is required and sensitive; the handler never reads them.
fn proofs_object(operation: &Operation, origin: &Origin) -> Option<ObjectSchema> {
    let proofs = operation.input.as_ref()?.proofs.as_ref()?;

    if proofs.is_empty() {
        return None;
    }

    let members: Vec<Property> = proofs
        .iter()
        .map(|proof| Property {
            sensitive: true,
            ..member(&proof.name, &proof.schema, origin)
        })
        .collect();
    let proofs_id = input_schema_id(operation.id.as_str(), PROOFS_PART);
    let mut segments = operation.name.segments.clone();

    segments.push(PROOFS_PART.to_owned());

    Some(ObjectSchema {
        name: Name {
            segments,
            role: NameRole::Schema,
            status: None,
        },
        ..object(&proofs_id, operation, NameRole::Schema, members, origin)
    })
}

fn part_params<'ir>(operation: &'ir Operation, role: &NameRole) -> Vec<&'ir Param> {
    match role {
        NameRole::Path => operation.params.path.iter().collect(),
        NameRole::Query => operation.params.query.iter().collect(),
        _ => handler_headers(operation),
    }
}

fn object(
    schema_id: &str,
    operation: &Operation,
    role: NameRole,
    members: Vec<Property>,
    origin: &Origin,
) -> ObjectSchema {
    ObjectSchema {
        properties: members,
        id: SchemaId::new(schema_id.to_owned()),
        name: Name {
            segments: operation.name.segments.clone(),
            role,
            status: None,
        },
        type_name: None,
        directions: vec![Direction::Input],
        examples: Vec::new(),
        docs: Docs::default(),
        extensions: IrMap::new(),
        origin: origin.clone(),
        deprecated: None,
    }
}

// A parameter's default goes to the emitter, which refuses a member default by name.
fn param_member(param: &Param, origin: &Origin) -> Property {
    Property {
        optional: !param.required,
        default: param.default.clone(),
        ..member(&param.name, &param.r#type, origin)
    }
}

// A required, non-null member.
fn member(name: &str, type_use: &TypeUse, origin: &Origin) -> Property {
    Property {
        name: name.to_owned(),
        r#type: type_use.clone(),
        optional: false,
        nullable: false,
        sensitive: false,
        restricted_to: None,
        default: None,
        deprecated: false,
        code_name: None,
        docs: Docs::default(),
        extensions: IrMap::new(),
        origin: origin.clone(),
        derived_from: None,
        examples: None,
    }
}
