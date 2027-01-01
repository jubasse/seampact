//! The variant of a union that sends a member without the restriction another variant puts on it.

use seampact_ir::{ContractIr, FieldRight, Operation, Schema, TypeUse};
use seampact_json::pointer_segments;
use seampact_plan::server_forms::{OPERATION_FIX, Refusals};
use seampact_target::IrLocation;

use super::held_members::EACH_VALUE;

/// Refuses the right of a reply's member that another variant of a union sends without that
/// restriction, for the field right at `at`; true when it is refused. A boundary finds the member
/// by its pointer, so it would hide that of the other variant too.
pub fn refuse_open_variant(
    ir: &ContractIr,
    operation: &Operation,
    field_right: &FieldRight,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> bool {
    let Some(variant) = pointer_segments(&field_right.pointer)
        .and_then(|segments| open_variant(ir, field_right.schema.as_str(), &segments, None))
    else {
        return false;
    };

    refusals.add(
        "fieldRight.union.unsupported",
        format!(
            "The route '{}' asks a right for the member '{}', which the variant '{variant}' of a union sends without that restriction: restrict it with the same right in both variants, or rename one of the two members.",
            operation.id.as_str(),
            field_right.pointer
        ),
        OPERATION_FIX,
        &at.below(&["pointer"]),
    );

    true
}

/// The variant of a union whose member at the end of `segments` below `schema_id` asks no right.
/// `variant` is the one of the union entered so far, none at the start.
fn open_variant<'ir>(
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
