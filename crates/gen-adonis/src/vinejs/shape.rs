//! The shape of each planned validator as plain data, which the generated `vine-support` module
//! turns into a `VineJS` schema. A referenced schema is written inline, which the plan allows since
//! a recursive schema is refused. The shape is the plan's own data: a scalar keeps its checks, so
//! no rule is restated here; a `uuid` check carries the layout it tests. Under `rules: native` a
//! check `VineJS` has a rule for is marked `native`, and the support module builds it with that
//! rule instead of the contract's check.

use seampact_diagnostics::InternalError;
use seampact_family_validators::{RulesMode, UUID_LAYOUT};
use seampact_ir::SchemaId;
use seampact_json::{JsonNumber, JsonObject, JsonValue};
use seampact_plan::validators::{
    BodyPlan, ObjectPlan, OperationInputPlan, ScalarBase, ScalarCheck, ScalarPlan, SchemaPlan,
    SchemasById, StringFormat, TypePlan, UnknownKeys,
};
use seampact_target::TargetFailure;

/// The contract rules `VineJS` has a rule of its own for: `minLength`, `maxLength`, `pattern`,
/// `minimum`, `maximum`, and the `uuid` format. `date-time` has no string rule, exclusive bounds
/// and `multipleOf` none at all: their contract checks stay.
const VINE_NATIVE_RULES: [&str; 5] = ["minLength", "maxLength", "pattern", "minimum", "maximum"];

/// The shape of one type plan.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a refused plan or a schema the plan has no validator for.
pub fn type_shape(
    plan: &TypePlan,
    schemas: &SchemasById<'_>,
    rules: RulesMode,
) -> Result<JsonValue, TargetFailure> {
    match plan {
        TypePlan::Refused => Err(InternalError::new(
            "codegen-adonis: a refused plan reached the VineJS renderer; generate returns the plan's refusals instead.",
        )
        .into()),
        TypePlan::Unknown { nullable } => Ok(JsonValue::object([
            ("kind", JsonValue::text("unknown")),
            ("nullable", JsonValue::Bool(*nullable)),
        ])),
        TypePlan::Schema { schema_id, .. } => {
            object_shape(&require_schema(schemas, schema_id)?.object, schemas, rules)
        }
        TypePlan::Enum {
            values,
            open_members,
        } => Ok(JsonValue::object([
            ("kind", JsonValue::text("enum")),
            (
                "values",
                JsonValue::Array(values.iter().map(|value| JsonValue::text(value)).collect()),
            ),
            ("open", JsonValue::Bool(*open_members)),
        ])),
        TypePlan::Scalar(ScalarPlan { base, checks }) => Ok(JsonValue::object([
            ("kind", JsonValue::text("scalar")),
            ("base", JsonValue::text(scalar_base_name(*base))),
            (
                "checks",
                JsonValue::Array(
                    checks
                        .iter()
                        .map(|check| shape_check(check, rules))
                        .collect(),
                ),
            ),
        ])),
        TypePlan::Array {
            items,
            min_items,
            max_items,
        } => {
            let mut shape = JsonObject::new();

            shape.insert("kind".to_owned(), JsonValue::text("array"));
            shape.insert("items".to_owned(), type_shape(items, schemas, rules)?);

            if let Some(min_items) = min_items {
                shape.insert("minItems".to_owned(), JsonValue::Number(JsonNumber::from_i64(*min_items)));
            }

            if let Some(max_items) = max_items {
                shape.insert("maxItems".to_owned(), JsonValue::Number(JsonNumber::from_i64(*max_items)));
            }

            Ok(JsonValue::Object(shape))
        }
    }
}

fn scalar_base_name(base: ScalarBase) -> &'static str {
    match base {
        ScalarBase::String => "string",
        ScalarBase::Integer => "integer",
        ScalarBase::Number => "number",
        ScalarBase::Boolean => "boolean",
    }
}

fn format_name(format: StringFormat) -> &'static str {
    match format {
        StringFormat::Uuid => "uuid",
        StringFormat::DateTime => "date-time",
    }
}

/// A check as the plan's own data, members in the plan's order.
fn check_data(check: &ScalarCheck) -> JsonObject {
    let count = |limit: i64| JsonValue::Number(JsonNumber::from_i64(limit));
    let rule = ("rule", JsonValue::text(check.rule()));

    JsonObject::from_members(match check {
        ScalarCheck::Format { format, message } => vec![
            rule,
            ("format", JsonValue::text(format_name(*format))),
            ("message", JsonValue::text(message)),
        ],
        ScalarCheck::MinLength { limit, message } | ScalarCheck::MaxLength { limit, message } => {
            vec![
                rule,
                ("limit", count(*limit)),
                ("message", JsonValue::text(message)),
            ]
        }
        ScalarCheck::Pattern {
            normalized,
            message,
        } => vec![
            rule,
            ("normalized", JsonValue::text(normalized)),
            ("message", JsonValue::text(message)),
        ],
        ScalarCheck::Minimum { literal }
        | ScalarCheck::Maximum { literal }
        | ScalarCheck::ExclusiveMinimum { literal }
        | ScalarCheck::ExclusiveMaximum { literal } => {
            vec![rule, ("literal", JsonValue::text(literal))]
        }
        ScalarCheck::MultipleOf {
            literal,
            integer_step,
            message,
        } => vec![
            rule,
            ("literal", JsonValue::text(literal)),
            ("integerStep", JsonValue::text(integer_step)),
            ("message", JsonValue::text(message)),
        ],
    })
}

fn shape_check(check: &ScalarCheck, rules: RulesMode) -> JsonValue {
    let mut data = check_data(check);

    if rules == RulesMode::Native && has_vine_rule(check) {
        data.insert("native".to_owned(), JsonValue::Bool(true));
    } else if matches!(
        check,
        ScalarCheck::Format {
            format: StringFormat::Uuid,
            ..
        }
    ) {
        data.insert("layout".to_owned(), JsonValue::text(UUID_LAYOUT));
    }

    JsonValue::Object(data)
}

fn has_vine_rule(check: &ScalarCheck) -> bool {
    match check {
        ScalarCheck::Format { format, .. } => *format == StringFormat::Uuid,
        other => VINE_NATIVE_RULES.contains(&other.rule()),
    }
}

/// The shape of one object plan.
///
/// # Errors
///
/// As [`type_shape`].
pub fn object_shape(
    plan: &ObjectPlan,
    schemas: &SchemasById<'_>,
    rules: RulesMode,
) -> Result<JsonValue, TargetFailure> {
    let mut fields = Vec::with_capacity(plan.fields.len());

    for field in &plan.fields {
        fields.push(JsonValue::object([
            ("key", JsonValue::text(&field.key)),
            ("optional", JsonValue::Bool(field.optional)),
            ("type", type_shape(&field.r#type, schemas, rules)?),
        ]));
    }

    Ok(JsonValue::object([
        ("kind", JsonValue::text("object")),
        ("unknownKeys", JsonValue::text(plan.unknown_keys.as_str())),
        ("fields", JsonValue::Array(fields)),
    ]))
}

/// The shape of one operation input: its path, query, headers and body, each present as the
/// operation declares it.
///
/// # Errors
///
/// As [`type_shape`].
pub fn operation_input_shape(
    plan: &OperationInputPlan,
    schemas: &SchemasById<'_>,
    rules: RulesMode,
) -> Result<JsonValue, TargetFailure> {
    let mut members: Vec<(&str, JsonValue)> = Vec::new();

    if let Some(path) = &plan.path {
        members.push(("path", object_shape(path, schemas, rules)?));
    }

    members.push(("query", object_shape(&plan.query, schemas, rules)?));

    if let Some(headers) = &plan.headers {
        members.push(("headers", object_shape(headers, schemas, rules)?));
    }

    if let Some(body) = &plan.body {
        members.push(("body", body_shape(body, schemas, rules)?));
    }

    let fields = members
        .into_iter()
        .map(|(key, shape)| {
            JsonValue::object([
                ("key", JsonValue::text(key)),
                ("optional", JsonValue::Bool(false)),
                ("type", shape),
            ])
        })
        .collect();

    Ok(JsonValue::object([
        ("kind", JsonValue::text("object")),
        ("unknownKeys", JsonValue::text(UnknownKeys::Strip.as_str())),
        ("fields", JsonValue::Array(fields)),
    ]))
}

fn body_shape(
    body: &BodyPlan,
    schemas: &SchemasById<'_>,
    rules: RulesMode,
) -> Result<JsonValue, TargetFailure> {
    if body.proof_fields.is_empty() {
        return type_shape(&body.r#type, schemas, rules);
    }

    let TypePlan::Schema { schema_id, .. } = &body.r#type else {
        return Err(InternalError::new(
            "codegen-adonis: proof fields beside a body that is not an object schema.",
        )
        .into());
    };

    let object = &require_schema(schemas, schema_id)?.object;
    let mut fields = object.fields.clone();

    fields.extend(body.proof_fields.iter().cloned());

    object_shape(
        &ObjectPlan {
            unknown_keys: object.unknown_keys,
            fields,
        },
        schemas,
        rules,
    )
}

fn require_schema<'plan>(
    schemas: &SchemasById<'plan>,
    schema_id: &SchemaId,
) -> Result<&'plan SchemaPlan, TargetFailure> {
    schemas.get(schema_id).copied().ok_or_else(|| {
        InternalError::new(format!(
            "codegen-adonis: the plan has no validator for the schema '{schema_id}'."
        ))
        .into()
    })
}

#[cfg(test)]
mod tests {
    use seampact_json::stringify_json;

    use super::*;

    fn no_schemas() -> SchemasById<'static> {
        SchemasById::new()
    }

    #[test]
    fn an_enum_value_prints_as_json_with_each_character_kept_or_escaped_as_javascript_does()
    -> Result<(), TargetFailure> {
        let plan = TypePlan::Enum {
            values: vec![
                "a\"b\\c".to_owned(),
                "x\u{2028}y\u{7f}\u{1}".to_owned(),
                "😀é".to_owned(),
            ],
            open_members: false,
        };
        let shape = type_shape(&plan, &no_schemas(), RulesMode::Native)?;

        assert_eq!(
            stringify_json(&shape),
            "{\"kind\":\"enum\",\"values\":[\"a\\\"b\\\\c\",\"x\u{2028}y\u{7f}\\u0001\",\"😀é\"],\"open\":false}"
        );

        Ok(())
    }

    #[test]
    fn an_array_keeps_its_bounds_after_its_items_and_omits_the_absent_one()
    -> Result<(), TargetFailure> {
        let plan = TypePlan::Array {
            items: Box::new(TypePlan::Unknown { nullable: true }),
            min_items: Some(0),
            max_items: None,
        };
        let shape = type_shape(&plan, &no_schemas(), RulesMode::Native)?;

        assert_eq!(
            stringify_json(&shape),
            r#"{"kind":"array","items":{"kind":"unknown","nullable":true},"minItems":0}"#
        );

        Ok(())
    }

    #[test]
    fn a_refused_plan_is_an_internal_failure() {
        let failure = type_shape(&TypePlan::Refused, &no_schemas(), RulesMode::Native);

        assert!(matches!(failure, Err(TargetFailure::Internal(_))));
    }

    #[test]
    fn a_native_uuid_check_is_marked_and_a_consistent_one_carries_the_layout() {
        let check = ScalarCheck::Format {
            format: StringFormat::Uuid,
            message: "Expected a UUID.".to_owned(),
        };

        assert_eq!(
            stringify_json(&shape_check(&check, RulesMode::Native)),
            r#"{"rule":"format","format":"uuid","message":"Expected a UUID.","native":true}"#
        );
        assert!(
            stringify_json(&shape_check(&check, RulesMode::SeampactConsistent))
                .contains(r#""layout":"^[0-9a-fA-F]{8}-"#)
        );
    }
}
