//! The JSON Schema 2020-12 (Ajv strict mode) of each planned validator. A referenced schema is
//! written inline, which the plan allows since a recursive schema is refused; the generated
//! schemas stay readable and need no `$ref`.

use seampact_diagnostics::InternalError;
use seampact_ir::SchemaId;
use seampact_js::js_number_of_text;
use seampact_json::{JsonNumber, JsonObject, JsonValue, MAX_SAFE_INTEGER};
use seampact_plan::validators::{
    BodyPlan, ObjectPlan, OperationInputPlan, ScalarBase, ScalarCheck, ScalarPlan, SchemaPlan,
    SchemasById, StringFormat, TypePlan, UnknownKeys,
};
use seampact_target::TargetFailure;

use super::support::{INTEGER_MULTIPLE_KEYWORD, MESSAGES_KEYWORD};

/// The schema of one type plan.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a refused plan or a schema the plan has no validator for.
pub fn type_schema(plan: &TypePlan, schemas: &SchemasById<'_>) -> Result<JsonValue, TargetFailure> {
    match plan {
        TypePlan::Refused => Err(InternalError::new(
            "codegen-fastify: a refused plan reached the Ajv renderer; generate returns the plan's refusals instead.",
        )
        .into()),
        TypePlan::Unknown { nullable } => {
            if *nullable {
                return Ok(JsonValue::object([]));
            }

            Ok(JsonValue::object([(
                "not",
                JsonValue::object([("type", JsonValue::text("null"))]),
            )]))
        }
        TypePlan::Schema { schema_id, .. } => {
            object_schema(&require_schema(schemas, schema_id)?.object, schemas)
                .map(JsonValue::Object)
        }
        TypePlan::Enum {
            values,
            open_members,
        } => {
            if *open_members {
                return Ok(JsonValue::object([("type", JsonValue::text("string"))]));
            }

            Ok(JsonValue::object([(
                "enum",
                JsonValue::Array(values.iter().map(|value| JsonValue::text(value)).collect()),
            )]))
        }
        TypePlan::Scalar(scalar) => scalar_schema(scalar).map(JsonValue::Object),
        TypePlan::Array {
            items,
            min_items,
            max_items,
        } => {
            let mut schema = JsonObject::new();

            schema.insert("type".to_owned(), JsonValue::text("array"));
            schema.insert("items".to_owned(), type_schema(items, schemas)?);

            if let Some(min_items) = min_items {
                schema.insert("minItems".to_owned(), count_value(*min_items));
            }

            if let Some(max_items) = max_items {
                schema.insert("maxItems".to_owned(), count_value(*max_items));
            }

            Ok(JsonValue::Object(schema))
        }
    }
}

fn count_value(count: i64) -> JsonValue {
    JsonValue::Number(JsonNumber::from_i64(count))
}

/// The schema of one object plan.
///
/// # Errors
///
/// As [`type_schema`].
pub fn object_schema(
    plan: &ObjectPlan,
    schemas: &SchemasById<'_>,
) -> Result<JsonObject, TargetFailure> {
    let mut properties = JsonObject::new();

    for field in &plan.fields {
        properties.insert(field.key.clone(), type_schema(&field.r#type, schemas)?);
    }

    let required: Vec<JsonValue> = plan
        .fields
        .iter()
        .filter(|field| !field.optional)
        .map(|field| JsonValue::text(&field.key))
        .collect();
    let mut schema = JsonObject::new();

    schema.insert("type".to_owned(), JsonValue::text("object"));
    schema.insert("properties".to_owned(), JsonValue::Object(properties));

    if !required.is_empty() {
        schema.insert("required".to_owned(), JsonValue::Array(required));
    }

    if plan.unknown_keys == UnknownKeys::Refuse {
        schema.insert("additionalProperties".to_owned(), JsonValue::Bool(false));
    }

    Ok(schema)
}

/// The schema of one operation input: its path, query, headers and body, each present as the
/// operation declares it.
///
/// # Errors
///
/// As [`type_schema`].
pub fn operation_input_schema(
    plan: &OperationInputPlan,
    schemas: &SchemasById<'_>,
) -> Result<JsonObject, TargetFailure> {
    let mut members: Vec<(&str, JsonValue)> = Vec::new();

    if let Some(path) = &plan.path {
        members.push(("path", JsonValue::Object(object_schema(path, schemas)?)));
    }

    members.push((
        "query",
        JsonValue::Object(object_schema(&plan.query, schemas)?),
    ));

    if let Some(headers) = &plan.headers {
        members.push((
            "headers",
            JsonValue::Object(object_schema(headers, schemas)?),
        ));
    }

    if let Some(body) = &plan.body {
        members.push(("body", body_schema(body, schemas)?));
    }

    let required = members
        .iter()
        .map(|(name, _)| JsonValue::text(name))
        .collect();
    let mut schema = JsonObject::new();

    schema.insert("type".to_owned(), JsonValue::text("object"));
    schema.insert(
        "properties".to_owned(),
        JsonValue::Object(JsonObject::from_members(members)),
    );
    schema.insert("required".to_owned(), JsonValue::Array(required));

    Ok(schema)
}

fn body_schema(body: &BodyPlan, schemas: &SchemasById<'_>) -> Result<JsonValue, TargetFailure> {
    if body.proof_fields.is_empty() {
        return type_schema(&body.r#type, schemas);
    }

    let TypePlan::Schema { schema_id, .. } = &body.r#type else {
        return Err(InternalError::new(
            "codegen-fastify: proof fields beside a body that is not an object schema.",
        )
        .into());
    };

    let object = &require_schema(schemas, schema_id)?.object;
    let mut fields = object.fields.clone();

    fields.extend(body.proof_fields.iter().cloned());

    object_schema(
        &ObjectPlan {
            unknown_keys: object.unknown_keys,
            fields,
        },
        schemas,
    )
    .map(JsonValue::Object)
}

fn require_schema<'plan>(
    schemas: &SchemasById<'plan>,
    schema_id: &SchemaId,
) -> Result<&'plan SchemaPlan, TargetFailure> {
    schemas.get(schema_id).copied().ok_or_else(|| {
        InternalError::new(format!(
            "codegen-fastify: the plan has no validator for the schema '{schema_id}'."
        ))
        .into()
    })
}

fn json_type(base: ScalarBase) -> &'static str {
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

fn scalar_schema(plan: &ScalarPlan) -> Result<JsonObject, TargetFailure> {
    let is_integer = plan.base == ScalarBase::Integer;
    let checks: Vec<&ScalarCheck> = if is_integer {
        without_bounds(&plan.checks)
    } else {
        plan.checks.iter().collect()
    };
    let bounds = if is_integer {
        safe_integer_bounds(&plan.checks)?
    } else {
        Vec::new()
    };
    let messages = check_messages(&checks)?;
    let mut schema = JsonObject::new();

    schema.insert("type".to_owned(), JsonValue::text(json_type(plan.base)));

    for check in &checks {
        let (rule, value) = scalar_rule(check)?;

        schema.insert(rule, value);
    }

    for (rule, value) in bounds {
        schema.insert(rule.to_owned(), value);
    }

    if !messages.is_empty() {
        schema.insert(MESSAGES_KEYWORD.to_owned(), JsonValue::Object(messages));
    }

    Ok(schema)
}

fn check_messages(checks: &[&ScalarCheck]) -> Result<JsonObject, TargetFailure> {
    let mut messages = JsonObject::new();

    for check in checks {
        if let Some(message) = message_of(check) {
            messages.insert(scalar_rule(check)?.0, JsonValue::text(message));
        }
    }

    Ok(messages)
}

fn message_of(check: &ScalarCheck) -> Option<&str> {
    match check {
        ScalarCheck::Format { message, .. }
        | ScalarCheck::MinLength { message, .. }
        | ScalarCheck::MaxLength { message, .. }
        | ScalarCheck::Pattern { message, .. }
        | ScalarCheck::MultipleOf { message, .. } => Some(message),
        ScalarCheck::Minimum { .. }
        | ScalarCheck::Maximum { .. }
        | ScalarCheck::ExclusiveMinimum { .. }
        | ScalarCheck::ExclusiveMaximum { .. } => None,
    }
}

fn scalar_rule(check: &ScalarCheck) -> Result<(String, JsonValue), TargetFailure> {
    let rule = match check {
        ScalarCheck::Format { format, .. } => ("format", JsonValue::text(format_name(*format))),
        ScalarCheck::MinLength { limit, .. } | ScalarCheck::MaxLength { limit, .. } => {
            (check.rule(), count_value(*limit))
        }
        ScalarCheck::Pattern { normalized, .. } => ("pattern", JsonValue::text(normalized)),
        ScalarCheck::MultipleOf {
            literal,
            integer_step,
            ..
        } => (
            INTEGER_MULTIPLE_KEYWORD,
            JsonValue::object([
                ("literal", JsonValue::text(literal)),
                ("step", JsonValue::text(integer_step)),
            ]),
        ),
        ScalarCheck::Minimum { literal }
        | ScalarCheck::Maximum { literal }
        | ScalarCheck::ExclusiveMinimum { literal }
        | ScalarCheck::ExclusiveMaximum { literal } => (check.rule(), number_of_literal(literal)?),
    };

    Ok((rule.0.to_owned(), rule.1))
}

/// `Number(literal)` as a JSON number.
fn number_of_literal(literal: &str) -> Result<JsonValue, TargetFailure> {
    number_value(js_number_of_text(literal)).ok_or_else(|| {
        InternalError::new(format!(
            "codegen-fastify: the bound '{literal}' is not a finite number."
        ))
        .into()
    })
}

fn number_value(value: f64) -> Option<JsonValue> {
    JsonNumber::from_f64(value).map(JsonValue::Number)
}

fn without_bounds(checks: &[ScalarCheck]) -> Vec<&ScalarCheck> {
    checks
        .iter()
        .filter(|check| {
            !matches!(
                check,
                ScalarCheck::Minimum { .. } | ScalarCheck::Maximum { .. }
            )
        })
        .collect()
}

/// The minimum and maximum of an integer, each clamped to the safe integers: an integer outside
/// them is no exact value in JavaScript.
fn safe_integer_bounds(
    checks: &[ScalarCheck],
) -> Result<Vec<(&'static str, JsonValue)>, TargetFailure> {
    let safe_limit = JsonNumber::from_i64(MAX_SAFE_INTEGER).to_f64();
    let declared_minimum = checks.iter().find_map(|check| match check {
        ScalarCheck::Minimum { literal } => Some(js_number_of_text(literal)),
        _ => None,
    });
    let declared_maximum = checks.iter().find_map(|check| match check {
        ScalarCheck::Maximum { literal } => Some(js_number_of_text(literal)),
        _ => None,
    });
    let minimum = declared_minimum.unwrap_or(-safe_limit).max(-safe_limit);
    let maximum = declared_maximum.unwrap_or(safe_limit).min(safe_limit);

    Ok(vec![
        ("minimum", finite_bound("minimum", minimum)?),
        ("maximum", finite_bound("maximum", maximum)?),
    ])
}

fn finite_bound(rule: &str, bound: f64) -> Result<JsonValue, TargetFailure> {
    number_value(bound).ok_or_else(|| {
        InternalError::new(format!(
            "codegen-fastify: the {rule} of an integer is not a finite number."
        ))
        .into()
    })
}

#[cfg(test)]
mod tests {
    use seampact_json::stringify_json;
    use seampact_plan::validators::FieldPlan;

    use super::*;

    fn no_schemas() -> SchemasById<'static> {
        SchemasById::new()
    }

    fn schema_text(plan: &TypePlan) -> Result<String, TargetFailure> {
        Ok(stringify_json(&type_schema(plan, &no_schemas())?))
    }

    fn integer(checks: Vec<ScalarCheck>) -> TypePlan {
        TypePlan::Scalar(ScalarPlan {
            base: ScalarBase::Integer,
            checks,
        })
    }

    fn minimum(literal: &str) -> ScalarCheck {
        ScalarCheck::Minimum {
            literal: literal.to_owned(),
        }
    }

    fn maximum(literal: &str) -> ScalarCheck {
        ScalarCheck::Maximum {
            literal: literal.to_owned(),
        }
    }

    #[test]
    fn an_integer_without_bounds_gets_the_safe_integers() -> Result<(), TargetFailure> {
        assert_eq!(
            schema_text(&integer(Vec::new()))?,
            r#"{"type":"integer","minimum":-9007199254740991,"maximum":9007199254740991}"#
        );

        Ok(())
    }

    #[test]
    fn an_integer_bound_beyond_the_safe_integers_is_clamped_and_one_inside_is_kept()
    -> Result<(), TargetFailure> {
        assert_eq!(
            schema_text(&integer(vec![
                minimum("-9007199254740993"),
                maximum("9007199254740993")
            ]))?,
            r#"{"type":"integer","minimum":-9007199254740991,"maximum":9007199254740991}"#
        );
        assert_eq!(
            schema_text(&integer(vec![minimum("-0"), maximum("1e3")]))?,
            r#"{"type":"integer","minimum":0,"maximum":1000}"#
        );

        Ok(())
    }

    #[test]
    fn a_number_keeps_its_bounds_as_the_checks_order_them_and_reads_each_literal_as_javascript()
    -> Result<(), TargetFailure> {
        let plan = TypePlan::Scalar(ScalarPlan {
            base: ScalarBase::Number,
            checks: vec![
                maximum("0.1"),
                minimum("-1.5e-7"),
                ScalarCheck::ExclusiveMinimum {
                    literal: "9007199254740993".to_owned(),
                },
            ],
        });

        assert_eq!(
            schema_text(&plan)?,
            r#"{"type":"number","maximum":0.1,"minimum":-1.5e-7,"exclusiveMinimum":9007199254740992}"#
        );

        Ok(())
    }

    #[test]
    fn a_string_keeps_each_rule_and_collects_the_messages_under_the_rule_names()
    -> Result<(), TargetFailure> {
        let plan = TypePlan::Scalar(ScalarPlan {
            base: ScalarBase::String,
            checks: vec![
                ScalarCheck::Format {
                    format: StringFormat::DateTime,
                    message: "Expected a date-time.".to_owned(),
                },
                ScalarCheck::MinLength {
                    limit: 1,
                    message: "Expected at least 1 character.".to_owned(),
                },
                ScalarCheck::Pattern {
                    normalized: "^\\d+$".to_owned(),
                    message: "Expected \"digits\".".to_owned(),
                },
            ],
        });

        assert_eq!(
            schema_text(&plan)?,
            concat!(
                r#"{"type":"string","format":"date-time","minLength":1,"pattern":"^\\d+$","#,
                r#""seampactMessages":{"format":"Expected a date-time.","#,
                r#""minLength":"Expected at least 1 character.","pattern":"Expected \"digits\"."}}"#
            )
        );

        Ok(())
    }

    #[test]
    fn a_multiple_of_is_the_keyword_with_its_literal_and_integer_step() -> Result<(), TargetFailure>
    {
        let plan = integer(vec![ScalarCheck::MultipleOf {
            literal: "0.5".to_owned(),
            integer_step: "5".to_owned(),
            message: "Expected a multiple of 0.5.".to_owned(),
        }]);

        assert_eq!(
            schema_text(&plan)?,
            concat!(
                r#"{"type":"integer","seampactIntegerMultipleOf":{"literal":"0.5","step":"5"},"#,
                r#""minimum":-9007199254740991,"maximum":9007199254740991,"#,
                r#""seampactMessages":{"seampactIntegerMultipleOf":"Expected a multiple of 0.5."}}"#
            )
        );

        Ok(())
    }

    #[test]
    fn an_unknown_value_is_any_value_when_nullable_and_anything_but_null_otherwise()
    -> Result<(), TargetFailure> {
        assert_eq!(schema_text(&TypePlan::Unknown { nullable: true })?, "{}");
        assert_eq!(
            schema_text(&TypePlan::Unknown { nullable: false })?,
            r#"{"not":{"type":"null"}}"#
        );

        Ok(())
    }

    #[test]
    fn an_enum_lists_its_values_or_accepts_any_string_when_open() -> Result<(), TargetFailure> {
        let values = vec!["a\"b".to_owned(), "x\u{2028}y".to_owned(), "😀".to_owned()];

        assert_eq!(
            schema_text(&TypePlan::Enum {
                values: values.clone(),
                open_members: false
            })?,
            "{\"enum\":[\"a\\\"b\",\"x\u{2028}y\",\"😀\"]}"
        );
        assert_eq!(
            schema_text(&TypePlan::Enum {
                values,
                open_members: true
            })?,
            r#"{"type":"string"}"#
        );

        Ok(())
    }

    #[test]
    fn an_array_keeps_the_bounds_it_has() -> Result<(), TargetFailure> {
        let plan = TypePlan::Array {
            items: Box::new(TypePlan::Unknown { nullable: true }),
            min_items: None,
            max_items: Some(0),
        };

        assert_eq!(
            schema_text(&plan)?,
            r#"{"type":"array","items":{},"maxItems":0}"#
        );

        Ok(())
    }

    fn field(key: &str, optional: bool) -> FieldPlan {
        FieldPlan {
            key: key.to_owned(),
            r#type: TypePlan::Unknown { nullable: true },
            optional,
        }
    }

    #[test]
    fn properties_follow_javascript_key_order_and_required_keeps_the_field_order()
    -> Result<(), TargetFailure> {
        let plan = ObjectPlan {
            unknown_keys: UnknownKeys::Refuse,
            fields: vec![
                field("b", false),
                field("10", false),
                field("2", true),
                field("a", false),
            ],
        };

        assert_eq!(
            stringify_json(&JsonValue::Object(object_schema(&plan, &no_schemas())?)),
            concat!(
                r#"{"type":"object","properties":{"2":{},"10":{},"b":{},"a":{}},"#,
                r#""required":["b","10","a"],"additionalProperties":false}"#
            )
        );

        Ok(())
    }

    #[test]
    fn an_object_with_no_required_field_that_strips_unknown_keys_has_neither_member()
    -> Result<(), TargetFailure> {
        let plan = ObjectPlan {
            unknown_keys: UnknownKeys::Strip,
            fields: vec![field("a", true)],
        };

        assert_eq!(
            stringify_json(&JsonValue::Object(object_schema(&plan, &no_schemas())?)),
            r#"{"type":"object","properties":{"a":{}}}"#
        );

        Ok(())
    }

    #[test]
    fn a_refused_plan_and_a_missing_schema_are_internal_failures() {
        let missing = TypePlan::Schema {
            schema_id: SchemaId::from_static("Nope"),
            export_name: "nope".to_owned(),
        };

        assert!(matches!(
            type_schema(&TypePlan::Refused, &no_schemas()),
            Err(TargetFailure::Internal(_))
        ));
        assert!(matches!(
            type_schema(&missing, &no_schemas()),
            Err(TargetFailure::Internal(_))
        ));
    }
}
