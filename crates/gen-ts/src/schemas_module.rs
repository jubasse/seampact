//! The schemas module: one type per enum and one per schema, used for every direction the schema
//! has (no slice form depends on the direction).

use seampact_family_typescript::{property_key, require_name};
use seampact_ir::{Enum, KnownSchemaRef, ObjectSchema, Property, TypeUse};
use seampact_json::{JsonValue, stringify_json};
use seampact_target::{IrLocation, NotGeneratedForm, TargetFailure, refuse_not_generated_yet};

use crate::type_expression::{TypeContext, type_expression};

/// The source of the schemas module, empty when the IR declares no enum and no schema.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout lacks a name of the IR it was planned from.
pub fn schemas_module_source(context: &mut TypeContext<'_>) -> Result<String, TargetFailure> {
    let ir = context.ir;
    let mut declarations: Vec<String> = Vec::new();

    for (enum_id, declaration) in &ir.enums {
        declarations.push(enum_declaration(enum_id.as_str(), declaration, context)?);
    }

    for (schema_id, schema) in &ir.schemas {
        let location = IrLocation::schema_location(schema_id.as_str());

        // The layout refuses an unknown schema kind before any module is written.
        let Ok(known) = KnownSchemaRef::try_from(schema) else {
            declarations.push(String::new());

            continue;
        };

        match known {
            KnownSchemaRef::Object(object) => {
                declarations.push(object_declaration(schema_id.as_str(), object, context)?);
            }
            KnownSchemaRef::Map(_) => {
                context.refusals.push(refuse_not_generated_yet(
                    NotGeneratedForm::SchemaMap,
                    &format!("The map schema '{schema_id}'"),
                    &location,
                ));
                declarations.push(String::new());
            }
            KnownSchemaRef::Union(_) => {
                context.refusals.push(refuse_not_generated_yet(
                    NotGeneratedForm::SchemaUnion,
                    &format!("The union schema '{schema_id}'"),
                    &location,
                ));
                declarations.push(String::new());
            }
        }
    }

    Ok(declarations.join("\n\n"))
}

fn enum_declaration(
    enum_id: &str,
    declaration: &Enum,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    let location = IrLocation::root().below(&["enums", enum_id]);

    if declaration.code_names.is_some() {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::EnumCodeNames,
            "An enum value's code name",
            &location.below(&["codeNames"]),
        ));
    }

    if declaration.fallback.is_some() {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::EnumFallback,
            "An open enum's fallback",
            &location.below(&["fallback"]),
        ));
    }

    let values: Vec<String> = declaration
        .values
        .iter()
        .map(|value| stringify_json(&JsonValue::text(value)))
        .collect();
    let type_name = require_name(&context.layout.enum_type_names, enum_id)?;
    let union = if values.is_empty() {
        "never".to_owned()
    } else {
        values.join(" | ")
    };

    Ok(format!("export type {type_name} = {union};"))
}

fn object_declaration(
    schema_id: &str,
    schema: &ObjectSchema,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    let location = IrLocation::schema_location(schema_id);
    let mut members: Vec<String> = Vec::new();

    for (index, property) in schema.properties.iter().enumerate() {
        members.push(property_member(
            property,
            &location.below(&["properties", &index.to_string()]),
            context,
        )?);
    }

    let type_name = require_name(&context.layout.schema_type_names, schema_id)?;

    Ok(format!(
        "export interface {type_name} {{\n{}\n}}",
        members.join("\n")
    ))
}

fn property_member(
    property: &Property,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    refuse_property_forms(property, location, context);

    let marker = if property.optional { "?" } else { "" };
    let type_text = type_expression(&property.r#type, &location.below(&["type"]), context)?;

    Ok(format!(
        "{}{marker}: {type_text};",
        property_key(&property.name)
    ))
}

fn refuse_property_forms(
    property: &Property,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) {
    // An opaque value is typed `unknown`, which holds null already.
    if property.nullable && !matches!(property.r#type, TypeUse::Opaque(_)) {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::TypeNullable,
            "A nullable property",
            &location.below(&["nullable"]),
        ));
    }

    if property.default.is_some() {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::PropertyDefault,
            "A property default",
            &location.below(&["default"]),
        ));
    }

    if property.code_name.is_some() {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::PropertyCodeName,
            "A property's code name",
            &location.below(&["codeName"]),
        ));
    }

    if property.restricted_to.is_some() && !property.optional {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::PropertyRestrictedToRequired,
            "A restricted property that is not optional",
            &location.below(&["restrictedTo"]),
        ));
    }
}
