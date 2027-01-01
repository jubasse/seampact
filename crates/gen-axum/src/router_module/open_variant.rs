//! The variant of a union that sends a member without the restriction another variant puts on it.

use seampact_family_rust::EACH_VALUE;
use seampact_ir::{ContractIr, Schema, TypeUse};

/// The variant of a union whose member at the end of `segments` below `schema_id` asks no right. The router finds the
/// member of a right by its pointer, so it would hide that one too. `variant` is the one of the union entered so far,
/// none at the start.
pub(super) fn open_variant<'ir>(
    ir: &'ir ContractIr,
    schema_id: &str,
    segments: &[String],
    variant: Option<&'ir str>,
) -> Option<&'ir str> {
    let (segment, rest) = segments.split_first()?;

    match ir.schemas.get(schema_id)? {
        Schema::Object(object) => {
            let property = object
                .properties
                .iter()
                .find(|property| property.name == *segment)?;

            if rest.is_empty() {
                return variant.filter(|_| property.restricted_to.is_none());
            }

            open_variant_below(ir, &property.r#type, rest, variant)
        }
        Schema::Map(map) if segment == EACH_VALUE => {
            open_variant_below(ir, &map.values, rest, variant)
        }
        Schema::Union(union) => union.variants.iter().find_map(|held| {
            let held_id = held.schema.as_str();

            open_variant(ir, held_id, segments, variant.or(Some(held_id)))
        }),
        Schema::Map(_) | Schema::Unknown(_) => None,
    }
}

/// The same below a value of `type_use`, in which `*` stands for each item of a list.
fn open_variant_below<'ir>(
    ir: &'ir ContractIr,
    type_use: &TypeUse,
    segments: &[String],
    variant: Option<&'ir str>,
) -> Option<&'ir str> {
    match type_use {
        TypeUse::Array(list) => {
            let (segment, rest) = segments.split_first()?;

            if segment != EACH_VALUE {
                return None;
            }

            open_variant_below(ir, &list.items, rest, variant)
        }
        TypeUse::Ref(held) => open_variant(ir, held.schema.as_str(), segments, variant),
        TypeUse::Scalar(_)
        | TypeUse::Enum(_)
        | TypeUse::Opaque(_)
        | TypeUse::File(_)
        | TypeUse::Unknown(_) => None,
    }
}
