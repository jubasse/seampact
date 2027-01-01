//! Whether the objects a contract names, or those a field pointer leads to, always have a member.

use seampact_ir::{ContractIr, FieldRight, Schema, TypeUse};
use seampact_json::pointer_segments;

use crate::type_mapping::is_nullable;

/// The segment of a field pointer that stands for each item of a list or each value of a map.
pub const EACH_VALUE: &str = "*";

/// Whether every object that declares the field of `field_right` has the member `name` too. The right
/// is not asked of a variant of a union without that field.
pub(super) fn has_holder_member(ir: &ContractIr, field_right: &FieldRight, name: &str) -> bool {
    let Some(segments) = pointer_segments(&field_right.pointer) else {
        return false;
    };
    let mut holders = Vec::new();

    add_holders(ir, field_right.schema.as_str(), &segments, &mut holders);

    !holders.is_empty() && holders.iter().all(|holder| has_member(ir, holder, name))
}

/// Adds to `holders` the schema of each object in a value of the schema `schema_id` that declares
/// the field `segments` lead to.
fn add_holders<'run>(
    ir: &'run ContractIr,
    schema_id: &'run str,
    segments: &[String],
    holders: &mut Vec<&'run str>,
) {
    let Some((segment, rest)) = segments.split_first() else {
        return;
    };

    match ir.schemas.get(schema_id) {
        Some(Schema::Object(object)) => {
            let declared = object
                .properties
                .iter()
                .find(|property| property.name == *segment);

            match declared {
                Some(_) if rest.is_empty() => holders.push(schema_id),
                Some(property) => add_held_holders(ir, &property.r#type, rest, holders),
                None => {}
            }
        }
        Some(Schema::Map(map)) if segment == EACH_VALUE => {
            add_held_holders(ir, &map.values, rest, holders);
        }
        Some(Schema::Union(union)) => {
            for variant in &union.variants {
                add_holders(ir, variant.schema.as_str(), segments, holders);
            }
        }
        Some(Schema::Map(_) | Schema::Unknown(_)) | None => {}
    }
}

/// The same for a value of `type_use`, in which `*` stands for each item of a list.
fn add_held_holders<'run>(
    ir: &'run ContractIr,
    type_use: &'run TypeUse,
    segments: &[String],
    holders: &mut Vec<&'run str>,
) {
    match type_use {
        TypeUse::Array(list) => {
            if let Some((segment, rest)) = segments.split_first()
                && segment == EACH_VALUE
            {
                add_held_holders(ir, &list.items, rest, holders);
            }
        }
        TypeUse::Ref(held) => add_holders(ir, held.schema.as_str(), segments, holders),
        TypeUse::Scalar(_)
        | TypeUse::Enum(_)
        | TypeUse::Opaque(_)
        | TypeUse::File(_)
        | TypeUse::Unknown(_) => {}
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
