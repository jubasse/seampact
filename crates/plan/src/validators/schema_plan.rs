//! The validator of one object schema in one direction.

use std::collections::HashSet;

use indexmap::{IndexMap, IndexSet};
use seampact_ir::{
    ContractIr, KnownSchemaRef, ObjectSchema, OpaqueTypeUse, Property, SchemaId, TypeUse,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, TargetFailure, refuse_not_generated_yet, require_name,
};

use crate::SchemaDirection;
use crate::validators::prototype_wire_name::refuse_prototype_wire_name;
use crate::validators::type_plan::{PlanContext, plan_type_use, referenced_schemas};
use crate::validators::{FieldPlan, ObjectPlan, UnknownKeys, ValidatorsLayout};

/// The validator of one object schema in one direction. An input refuses unknown keys and
/// reports every issue (ADR 0003 section 4), an output strips them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaPlan {
    /// The schema.
    pub schema_id: SchemaId,
    /// Its validator export in the layout.
    pub export_name: String,
    /// Its object validator.
    pub object: ObjectPlan,
}

/// The schemas of one direction by id, for a renderer that writes a reference inline.
pub type SchemasById<'plan> = IndexMap<&'plan SchemaId, &'plan SchemaPlan>;

/// A schema plan and the schemas its properties refer to.
struct PlannedSchema {
    plan: SchemaPlan,
    dependencies: IndexSet<SchemaId>,
}

/// The validators of the schemas used in one direction, each after the schemas it references.
pub(super) fn plan_schema_module(
    direction: SchemaDirection,
    ir: &ContractIr,
    layout: &ValidatorsLayout,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<SchemaPlan>, TargetFailure> {
    let mut planned: Vec<PlannedSchema> = Vec::new();

    for (schema_id, schema) in &ir.schemas {
        if !require_name(&layout.schema_directions, schema_id)?.contains(&direction) {
            continue;
        }

        // The layout refuses an unknown schema kind before any module is planned.
        let Ok(known) = KnownSchemaRef::try_from(schema) else {
            continue;
        };

        match known {
            KnownSchemaRef::Object(object) => {
                let mut context = PlanContext {
                    ir,
                    layout,
                    refusals: &mut *refusals,
                    direction,
                };

                planned.push(object_schema_plan(schema_id, object, &mut context)?);
            }
            KnownSchemaRef::Map(_) => refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::SchemaMap,
                &format!("The map schema '{schema_id}'"),
                &IrLocation::schema_location(schema_id.as_str()),
            )),
            KnownSchemaRef::Union(_) => refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::SchemaUnion,
                &format!("The union schema '{schema_id}'"),
                &IrLocation::schema_location(schema_id.as_str()),
            )),
        }
    }

    Ok(dependency_order(&planned, refusals))
}

fn object_schema_plan(
    schema_id: &SchemaId,
    schema: &ObjectSchema,
    context: &mut PlanContext<'_>,
) -> Result<PlannedSchema, TargetFailure> {
    let location = IrLocation::schema_location(schema_id.as_str());
    let mut fields = Vec::with_capacity(schema.properties.len());

    for (index, property) in schema.properties.iter().enumerate() {
        fields.push(property_field(
            property,
            &location.below_index("properties", index),
            context,
        )?);
    }

    let dependencies: IndexSet<SchemaId> = fields
        .iter()
        .flat_map(|field| referenced_schemas(&field.r#type))
        .cloned()
        .collect();

    Ok(PlannedSchema {
        plan: SchemaPlan {
            schema_id: schema_id.clone(),
            export_name: require_name(&context.layout.schema_export_names, schema_id)?.clone(),
            object: ObjectPlan {
                unknown_keys: unknown_keys_of(context.direction),
                fields,
            },
        },
        dependencies,
    })
}

/// An input refuses unknown keys and reports every issue (ADR 0003 section 4), an output strips
/// them.
const fn unknown_keys_of(direction: SchemaDirection) -> UnknownKeys {
    match direction {
        SchemaDirection::Input => UnknownKeys::Refuse,
        SchemaDirection::Output => UnknownKeys::Strip,
    }
}

fn property_field(
    property: &Property,
    location: &IrLocation,
    context: &mut PlanContext<'_>,
) -> Result<FieldPlan, TargetFailure> {
    refuse_property_forms(property, location, context.refusals);
    refuse_prototype_wire_name(&property.name, location, context.refusals);

    // A nullable opaque property moves its `nullable` back onto the type use it holds for
    // (ADR 0003 section 2).
    let nullable_opaque;
    let type_use = match &property.r#type {
        TypeUse::Opaque(opaque) if property.nullable => {
            nullable_opaque = TypeUse::Opaque(OpaqueTypeUse {
                nullable: Some(true),
                ..opaque.clone()
            });

            &nullable_opaque
        }
        written => written,
    };

    Ok(FieldPlan {
        key: property.name.clone(),
        r#type: plan_type_use(type_use, &location.below(&["type"]), context)?,
        optional: property.optional,
    })
}

fn refuse_property_forms(property: &Property, location: &IrLocation, refusals: &mut Vec<Refusal>) {
    if property.nullable && !matches!(property.r#type, TypeUse::Opaque(_)) {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::TypeNullable,
            "A nullable property",
            &location.below(&["nullable"]),
        ));
    }

    if property.default.is_some() {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::PropertyDefault,
            "A property default",
            &location.below(&["default"]),
        ));
    }

    if property.code_name.is_some() {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::PropertyCodeName,
            "A property's code name",
            &location.below(&["codeName"]),
        ));
    }

    if property.restricted_to.is_some() && !property.optional {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::PropertyRestrictedToRequired,
            "A restricted property that is not optional",
            &location.below(&["restrictedTo"]),
        ));
    }
}

/// The depth-first walk of `dependency_order`: what is placed, and what is being visited.
struct DependencyWalk<'planned, 'refusals> {
    by_id: IndexMap<&'planned SchemaId, &'planned PlannedSchema>,
    ordered: Vec<SchemaPlan>,
    done: HashSet<&'planned SchemaId>,
    in_progress: HashSet<&'planned SchemaId>,
    refusals: &'refusals mut Vec<Refusal>,
}

impl<'planned> DependencyWalk<'planned, '_> {
    fn visit(&mut self, schema: &'planned PlannedSchema) {
        let schema_id = &schema.plan.schema_id;

        if self.done.contains(schema_id) {
            return;
        }

        if self.in_progress.contains(schema_id) {
            self.refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::SchemaRecursive,
                &format!(
                    "The schema '{schema_id}', which references itself through its properties,"
                ),
                &IrLocation::schema_location(schema_id.as_str()),
            ));

            return;
        }

        self.in_progress.insert(schema_id);

        for dependency in &schema.dependencies {
            if let Some(referenced) = self.by_id.get(dependency).copied() {
                self.visit(referenced);
            }
        }

        self.in_progress.remove(schema_id);
        self.done.insert(schema_id);
        self.ordered.push(schema.plan.clone());
    }
}

fn dependency_order(planned: &[PlannedSchema], refusals: &mut Vec<Refusal>) -> Vec<SchemaPlan> {
    let mut walk = DependencyWalk {
        by_id: planned
            .iter()
            .map(|schema| (&schema.plan.schema_id, schema))
            .collect(),
        ordered: Vec::new(),
        done: HashSet::new(),
        in_progress: HashSet::new(),
        refusals,
    };

    for schema in planned {
        walk.visit(schema);
    }

    walk.ordered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planned(schema_id: &str, dependencies: &[&str]) -> PlannedSchema {
        PlannedSchema {
            plan: SchemaPlan {
                schema_id: SchemaId::new(schema_id.to_owned()),
                export_name: format!("{schema_id}Schema"),
                object: ObjectPlan {
                    unknown_keys: UnknownKeys::Refuse,
                    fields: Vec::new(),
                },
            },
            dependencies: dependencies
                .iter()
                .map(|dependency| SchemaId::new((*dependency).to_owned()))
                .collect(),
        }
    }

    fn ordered_ids(ordered: &[SchemaPlan]) -> Vec<&str> {
        ordered
            .iter()
            .map(|schema| schema.schema_id.as_str())
            .collect()
    }

    #[test]
    fn a_property_code_name_is_refused_at_its_member() {
        let property: Property = serde_json::from_value(serde_json::json!({
            "name": "title",
            "codeName": { "segments": ["heading"], "role": "schema" },
            "type": { "kind": "scalar", "type": "string", "refinements": {} },
            "optional": false,
            "nullable": false,
            "sensitive": false,
            "deprecated": false,
            "docs": {},
            "extensions": {},
            "origin": { "layer": "api", "pointer": "/schemas/Task" },
        }))
        .unwrap();
        let mut refusals = Vec::new();

        refuse_property_forms(
            &property,
            &IrLocation::schema_location("Task"),
            &mut refusals,
        );

        assert_eq!(refusals.len(), 1, "{refusals:?}");
        assert_eq!(refusals[0].code, "property.codeName.unsupported");
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/schemas/Task/codeName")
        );
    }

    #[test]
    fn places_each_schema_after_the_schemas_it_references() {
        let schemas = [
            planned("Page", &["Task", "Label"]),
            planned("Task", &["Label"]),
            planned("Label", &[]),
        ];
        let mut refusals = Vec::new();

        let ordered = dependency_order(&schemas, &mut refusals);

        assert_eq!(ordered_ids(&ordered), ["Label", "Task", "Page"]);
        assert_eq!(refusals, []);
    }

    #[test]
    fn keeps_the_declaration_order_of_schemas_with_no_dependency() {
        let schemas = [
            planned("B", &[]),
            planned("A", &[]),
            planned("C", &["Missing"]),
        ];
        let mut refusals = Vec::new();

        let ordered = dependency_order(&schemas, &mut refusals);

        assert_eq!(ordered_ids(&ordered), ["B", "A", "C"]);
    }

    #[test]
    fn a_schema_that_references_itself_is_refused_once_and_still_placed() {
        let schemas = [planned("A", &["B"]), planned("B", &["A"])];
        let mut refusals = Vec::new();

        let ordered = dependency_order(&schemas, &mut refusals);

        assert_eq!(ordered_ids(&ordered), ["B", "A"]);
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].code, "schema.recursive.unsupported");
        assert_eq!(refusals[0].member.as_deref(), Some("/schemas/A"));
        assert!(
            refusals[0]
                .message
                .starts_with("The schema 'A', which references itself through its properties,"),
            "{}",
            refusals[0].message
        );
    }
}
