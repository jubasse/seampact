//! The unions a member of the body tells apart, for a target that writes them.

use seampact_ir::{ContractIr, KnownSchemaRef, SchemaId, UnionSchema, UnionTag};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, TargetFailure, refuse_not_generated_yet,
    refuse_unknown_value_at, require_name,
};

use crate::refuse_undeclared_schema;
use crate::validators::ValidatorsLayout;
use crate::validators::type_plan::WrittenForms;

/// The validator of a union, the same in both directions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnionPlan {
    /// The schema.
    pub schema_id: SchemaId,
    /// Its validator export in the layout.
    pub export_name: String,
    /// The member of the value that holds the tag; no variant declares it.
    pub tag_key: String,
    /// The variants, in declaration order.
    pub variants: Vec<UnionVariantPlan>,
}

/// One variant of a union.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnionVariantPlan {
    /// The value of the tag.
    pub tag: String,
    /// The schema of the variant.
    pub schema_id: SchemaId,
    /// Its validator export in the layout.
    pub export_name: String,
}

/// The unions of `ir`; none for a target that does not write them, which refuses them with the other schemas.
pub(super) fn plan_unions(
    ir: &ContractIr,
    layout: &ValidatorsLayout,
    written_forms: WrittenForms,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<UnionPlan>, TargetFailure> {
    let mut unions = Vec::new();

    if !written_forms.contains(&NotGeneratedForm::SchemaUnion) {
        return Ok(unions);
    }

    for (schema_id, schema) in &ir.schemas {
        let Ok(KnownSchemaRef::Union(union)) = KnownSchemaRef::try_from(schema) else {
            continue;
        };
        let location = IrLocation::schema_location(schema_id.as_str());

        if let Some(tag_key) = body_tag_key(union, &location.below(&["tag"]), refusals) {
            unions.push(UnionPlan {
                schema_id: schema_id.clone(),
                export_name: require_name(&layout.schema_export_names, schema_id)?.clone(),
                tag_key,
                variants: variant_plans(union, ir, layout, &location, refusals)?,
            });
        }
    }

    Ok(unions)
}

fn body_tag_key(
    union: &UnionSchema,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Option<String> {
    match &union.tag {
        UnionTag::Body(tag) => return Some(tag.property.clone()),
        UnionTag::Header(_) => refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::InputUnionHeaderTag,
            "A union told by a header",
            location,
        )),
        UnionTag::Unknown(unknown) => refusals.push(refuse_unknown_value_at(
            &location.below(&["in"]),
            unknown.tag(),
        )),
    }

    None
}

fn variant_plans(
    union: &UnionSchema,
    ir: &ContractIr,
    layout: &ValidatorsLayout,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<UnionVariantPlan>, TargetFailure> {
    let mut variants = Vec::with_capacity(union.variants.len());

    for (index, variant) in union.variants.iter().enumerate() {
        if !ir.schemas.contains_key(&variant.schema) {
            refusals.push(refuse_undeclared_schema(
                variant.schema.as_str(),
                &location.below_index("variants", index),
            ));

            continue;
        }

        variants.push(UnionVariantPlan {
            tag: variant.tag.clone(),
            schema_id: variant.schema.clone(),
            export_name: require_name(&layout.schema_export_names, &variant.schema)?.clone(),
        });
    }

    Ok(variants)
}
