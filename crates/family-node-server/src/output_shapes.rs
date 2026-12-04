//! The shape of each output schema's values, which the runtime reads to find a value to validate
//! or to render.

use seampact_ir::{ContractIr, Schema, TypeUse};
use seampact_plan::validators::refuse_prototype_wire_name;
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet, refuse_unknown_value_at,
};

use crate::route_table_source::SourceValue;

const OUTPUT_DIRECTION: &str = "output";

fn leaf_shape() -> SourceValue {
    SourceValue::object([("kind", SourceValue::text("leaf"))])
}

/// The shape of a value of `type_use`; a value the runtime does not read is pushed on `refusals`
/// and shaped as a leaf.
pub fn value_shape(
    type_use: &TypeUse,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let (form, kind) = match type_use {
        TypeUse::Unknown(unknown) => {
            refusals.push(refuse_unknown_value_at(
                &location.below(&["kind"]),
                unknown.tag(),
            ));

            return leaf_shape();
        }
        TypeUse::Scalar(_) | TypeUse::Enum(_) => return leaf_shape(),
        TypeUse::Ref(reference) => {
            return SourceValue::object([
                ("kind", SourceValue::text("ref")),
                ("schema", SourceValue::text(reference.schema.as_str())),
            ]);
        }
        TypeUse::Array(array) => {
            return SourceValue::object([
                ("kind", SourceValue::text("array")),
                (
                    "items",
                    value_shape(&array.items, &location.below(&["items"]), refusals),
                ),
            ]);
        }
        TypeUse::Opaque(_) => (NotGeneratedForm::OutputOpaque, "opaque"),
        TypeUse::File(_) => (NotGeneratedForm::OutputFile, "file"),
    };

    refusals.push(refuse_not_generated_yet(
        form,
        &format!("A '{kind}' output value"),
        location,
    ));

    leaf_shape()
}

/// The shapes of the output object schemas of `ir`, by schema id; a schema the runtime cannot
/// read is pushed on `refusals`.
pub fn output_shapes(ir: &ContractIr, refusals: &mut Vec<Refusal>) -> SourceValue {
    let mut shapes: Vec<(&str, SourceValue)> = Vec::new();

    for (schema_id, schema) in &ir.schemas {
        let location = IrLocation::schema_location(schema_id.as_str());
        let (directions, kind) = match schema {
            Schema::Unknown(unknown) => {
                refusals.push(refuse_unknown_value_at(
                    &location.below(&["kind"]),
                    unknown.tag(),
                ));

                continue;
            }
            Schema::Object(object) => (&object.directions, "object"),
            Schema::Map(map) => (&map.directions, "map"),
            Schema::Union(union) => (&union.directions, "union"),
        };

        if !directions
            .iter()
            .any(|direction| direction.as_str() == OUTPUT_DIRECTION)
        {
            continue;
        }

        let Schema::Object(object) = schema else {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::OutputSchema,
                &format!("A '{kind}' output schema"),
                &location,
            ));

            continue;
        };
        let properties: Vec<(&str, SourceValue)> = object
            .properties
            .iter()
            .enumerate()
            .map(|(index, property)| {
                let property_location = location.below_index("properties", index);

                refuse_prototype_wire_name(&property.name, &property_location, refusals);

                (
                    property.name.as_str(),
                    value_shape(
                        &property.r#type,
                        &property_location.below(&["type"]),
                        refusals,
                    ),
                )
            })
            .collect();

        shapes.push((
            schema_id.as_str(),
            SourceValue::object([
                ("kind", SourceValue::text("object")),
                ("properties", SourceValue::object(properties)),
            ]),
        ));
    }

    SourceValue::object(shapes)
}
