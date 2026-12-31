//! Whether the objects a contract names, or those a field pointer leads to, always have a member.

use seampact_ir::{ContractIr, FieldRight, Schema, TypeUse};
use seampact_json::pointer_segments;

use crate::type_mapping::is_nullable;

/// The segment of a field pointer that stands for each item of a list or each value of a map.
pub const EACH_VALUE: &str = "*";

/// Whether every object that holds the field of `field_right` has the member `name`.
pub(super) fn has_holder_member(ir: &ContractIr, field_right: &FieldRight, name: &str) -> bool {
    pointer_segments(&field_right.pointer)
        .is_some_and(|segments| every_holder_has(ir, field_right.schema.as_str(), &segments, name))
}

/// Whether every object in a value of the schema `schema_id` that holds the field `segments` lead
/// to has the member `name`.
fn every_holder_has(ir: &ContractIr, schema_id: &str, segments: &[String], name: &str) -> bool {
    let Some((segment, rest)) = segments.split_first() else {
        return false;
    };

    match ir.schemas.get(schema_id) {
        Some(Schema::Object(_)) if rest.is_empty() => has_member(ir, schema_id, name),
        Some(Schema::Object(object)) => object
            .properties
            .iter()
            .find(|property| property.name == *segment)
            .is_some_and(|property| every_held_has(ir, &property.r#type, rest, name)),
        Some(Schema::Map(map)) => {
            segment == EACH_VALUE && every_held_has(ir, &map.values, rest, name)
        }
        Some(Schema::Union(union)) => union
            .variants
            .iter()
            .all(|variant| every_holder_has(ir, variant.schema.as_str(), segments, name)),
        Some(Schema::Unknown(_)) | None => false,
    }
}

/// The same for a value of `type_use`, in which `*` stands for each item of a list.
fn every_held_has(ir: &ContractIr, type_use: &TypeUse, segments: &[String], name: &str) -> bool {
    match type_use {
        TypeUse::Array(list) => segments.split_first().is_some_and(|(segment, rest)| {
            segment == EACH_VALUE && every_held_has(ir, &list.items, rest, name)
        }),
        TypeUse::Ref(held) => every_holder_has(ir, held.schema.as_str(), segments, name),
        TypeUse::Scalar(_)
        | TypeUse::Enum(_)
        | TypeUse::Opaque(_)
        | TypeUse::File(_)
        | TypeUse::Unknown(_) => false,
    }
}

/// Whether every value of the schema `schema_id` has the member `name`.
pub(super) fn has_member(ir: &ContractIr, schema_id: &str, name: &str) -> bool {
    match ir.schemas.get(schema_id) {
        Some(Schema::Object(object)) => object.properties.iter().any(|property| {
            property.name == name
                && !property.optional
                && property.default.is_none()
                && !is_nullable(&property.r#type)
        }),
        Some(Schema::Union(union)) => union
            .variants
            .iter()
            .all(|variant| has_member(ir, variant.schema.as_str(), name)),
        Some(Schema::Map(_) | Schema::Unknown(_)) | None => false,
    }
}
