//! The yup validator of a planned type use, without its presence.

use seampact_diagnostics::InternalError;
use seampact_family_typescript::{property_key, string_literal};
use seampact_family_validators::{RulesMode, UUID_LAYOUT, WireCheck};
use seampact_json::{JsonValue, stringify_json};
use seampact_plan::validators::{
    FieldPlan, ObjectPlan, ScalarBase, ScalarCheck, ScalarPlan, StringFormat, TypePlan, UnknownKeys,
};
use seampact_target::TargetFailure;

use crate::module_rendering::ModuleRendering;
use crate::yup_support::UNKNOWN_KEYS_TEST;

/// The bounds a plain integer is held to: the safe range of ADR 0003.
const SAFE_INTEGER_MINIMUM_MESSAGE: &str = "Expected at least -9007199254740991.";
const SAFE_INTEGER_MAXIMUM_MESSAGE: &str = "Expected at most 9007199254740991.";

/// A rule that bounds a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoundRule {
    Minimum,
    Maximum,
    ExclusiveMinimum,
    ExclusiveMaximum,
}

impl BoundRule {
    const fn words(self) -> &'static str {
        match self {
            Self::Minimum => "at least",
            Self::Maximum => "at most",
            Self::ExclusiveMinimum => "more than",
            Self::ExclusiveMaximum => "less than",
        }
    }
}

/// What a numeric rule leaves to the type check: an integer's rules skip a value that is no
/// integer, a number's one that is not finite, so a value of the wrong type reports its type
/// alone, as zod's aborting checks do.
const fn numeric_rule_skip(base: ScalarBase) -> Option<&'static str> {
    match base {
        ScalarBase::Integer => Some("!Number.isInteger(value)"),
        ScalarBase::Number => Some("!Number.isFinite(value)"),
        ScalarBase::String | ScalarBase::Boolean => None,
    }
}

/// A number is finite, as the zod validators read it; yup checks neither (JSON `1e999` is
/// Infinity).
fn finite_number_test() -> String {
    named_test(
        "type",
        "Expected a finite number.",
        "Number.isFinite(value)",
    )
}

/// A plain integer is in the safe range of ADR 0003.
fn safe_integer_bounds() -> String {
    [
        numeric_test(
            ScalarBase::Integer,
            "minimum",
            SAFE_INTEGER_MINIMUM_MESSAGE,
            "value >= -Number.MAX_SAFE_INTEGER",
        ),
        numeric_test(
            ScalarBase::Integer,
            "maximum",
            SAFE_INTEGER_MAXIMUM_MESSAGE,
            "value <= Number.MAX_SAFE_INTEGER",
        ),
    ]
    .concat()
}

/// Every leaf is strict, so yup casts nothing: a value of another type is an issue. A query or
/// header value arrives already decoded.
fn base_validator(base: ScalarBase) -> String {
    match base {
        ScalarBase::String => "yup.string().strict()".to_owned(),
        ScalarBase::Integer => {
            format!("yup.number().strict().integer(){}", safe_integer_bounds())
        }
        ScalarBase::Number => format!("yup.number().strict(){}", finite_number_test()),
        ScalarBase::Boolean => "yup.boolean().strict()".to_owned(),
    }
}

/// The yup validator of a planned type use, without its presence.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan reaches it.
pub fn validator_expression(
    plan: &TypePlan,
    context: &mut ModuleRendering,
) -> Result<String, TargetFailure> {
    match plan {
        TypePlan::Refused => Err(InternalError::new(
            "codegen-yup: a refused plan reached the renderer; generate returns the plan's refusals instead.",
        )
        .into()),
        TypePlan::Unknown { nullable } => Ok(if *nullable {
            "yup.mixed().nullable()".to_owned()
        } else {
            "yup.mixed()".to_owned()
        }),
        TypePlan::Schema { export_name, .. } => Ok(context.refer_to_schema(export_name)),
        TypePlan::Enum {
            values,
            open_members,
        } => Ok(enum_validator(values, *open_members)),
        TypePlan::Scalar(scalar) => Ok(scalar_validator(scalar, context)),
        TypePlan::Array {
            items,
            min_items,
            max_items,
        } => {
            let items = present_validator(items, context)?;
            let minimum = min_items.map_or_else(String::new, |count| format!(".min({count})"));
            let maximum = max_items.map_or_else(String::new, |count| format!(".max({count})"));

            // Not strict: an array of objects is cast item by item, which strips the undeclared
            // keys of an output.
            Ok(format!("yup.array().of({items}){minimum}{maximum}"))
        }
    }
}

fn enum_validator(values: &[String], open_members: bool) -> String {
    if open_members {
        return "yup.string().strict()".to_owned();
    }

    let listed = JsonValue::Array(values.iter().map(|value| JsonValue::text(value)).collect());

    // A named test, not `oneOf`: yup lets a nullable schema skip `oneOf`, and null must be an
    // enum issue.
    format!(
        "yup.mixed().nullable(){}",
        named_test(
            "enum",
            "Expected one of the declared values.",
            &format!(
                "({} as readonly unknown[]).includes(value)",
                stringify_json(&listed)
            ),
        )
    )
}

fn present_validator(
    plan: &TypePlan,
    context: &mut ModuleRendering,
) -> Result<String, TargetFailure> {
    Ok(format!(
        "{}.defined()",
        validator_expression(plan, context)?
    ))
}

/// The text of a `yup.object({ ... })` validator.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan reaches it.
pub fn object_expression(
    plan: &ObjectPlan,
    context: &mut ModuleRendering,
) -> Result<String, TargetFailure> {
    let object = format!(
        "yup.object({{\n{}\n}})",
        field_members(&plan.fields, context)?
    );

    Ok(match plan.unknown_keys {
        UnknownKeys::Refuse => format!(
            "{object}.strict().default(undefined).test({})",
            context.support_name(UNKNOWN_KEYS_TEST)
        ),
        UnknownKeys::Strip => format!("{object}.noUnknown().default(undefined)"),
    })
}

/// The members of an object validator, one per line.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan reaches it.
pub fn field_members(
    fields: &[FieldPlan],
    context: &mut ModuleRendering,
) -> Result<String, TargetFailure> {
    let mut members: Vec<String> = Vec::new();

    for field in fields {
        members.push(format!(
            "{}: {},",
            property_key(&field.key),
            field_validator(field, context)?
        ));
    }

    Ok(members.join("\n"))
}

fn field_validator(
    field: &FieldPlan,
    context: &mut ModuleRendering,
) -> Result<String, TargetFailure> {
    if field.optional {
        return Ok(format!(
            "{}.optional()",
            validator_expression(&field.r#type, context)?
        ));
    }

    present_validator(&field.r#type, context)
}

fn scalar_validator(plan: &ScalarPlan, context: &mut ModuleRendering) -> String {
    let checks: String = plan
        .checks
        .iter()
        .map(|check| {
            if context.rules == RulesMode::Native {
                native_scalar_check(check, plan.base, context)
            } else {
                scalar_check(check, plan.base, context)
            }
        })
        .collect();

    format!("{}{checks}", base_validator(plan.base))
}

fn native_scalar_check(
    check: &ScalarCheck,
    base: ScalarBase,
    context: &mut ModuleRendering,
) -> String {
    match check {
        ScalarCheck::Format {
            format: StringFormat::Uuid,
            message,
        } => format!(".uuid({})", string_literal(message)),
        ScalarCheck::Format {
            format: StringFormat::DateTime,
            message,
        } => format!(
            ".datetime({{ allowOffset: true, message: {} }})",
            string_literal(message)
        ),
        ScalarCheck::MinLength { limit, message } => {
            format!(".min({limit}, {})", string_literal(message))
        }
        ScalarCheck::MaxLength { limit, message } => {
            format!(".max({limit}, {})", string_literal(message))
        }
        ScalarCheck::Pattern {
            normalized,
            message,
        } => format!(
            ".matches(new RegExp({}, \"u\"), {})",
            string_literal(normalized),
            string_literal(message)
        ),
        ScalarCheck::Minimum { literal } => {
            format!(
                ".min({literal}, {})",
                bound_message_literal(BoundRule::Minimum, literal)
            )
        }
        ScalarCheck::Maximum { literal } => {
            format!(
                ".max({literal}, {})",
                bound_message_literal(BoundRule::Maximum, literal)
            )
        }
        ScalarCheck::ExclusiveMinimum { literal } => format!(
            ".moreThan({literal}, {})",
            bound_message_literal(BoundRule::ExclusiveMinimum, literal)
        ),
        ScalarCheck::ExclusiveMaximum { literal } => format!(
            ".lessThan({literal}, {})",
            bound_message_literal(BoundRule::ExclusiveMaximum, literal)
        ),
        ScalarCheck::MultipleOf { .. } => scalar_check(check, base, context),
    }
}

fn scalar_check(check: &ScalarCheck, base: ScalarBase, context: &mut ModuleRendering) -> String {
    let rule = check.rule();

    match check {
        ScalarCheck::Format {
            format: StringFormat::Uuid,
            message,
        } => named_test(rule, message, &format!("/{UUID_LAYOUT}/.test(value)")),
        ScalarCheck::Format {
            format: StringFormat::DateTime,
            message,
        } => named_test(
            rule,
            message,
            &format!("{}(value)", context.wire_check(WireCheck::IsDateTime)),
        ),
        ScalarCheck::MinLength { limit, message } => named_test(
            rule,
            message,
            &format!(
                "{}(value) >= {limit}",
                context.wire_check(WireCheck::CodePointLength)
            ),
        ),
        ScalarCheck::MaxLength { limit, message } => named_test(
            rule,
            message,
            &format!(
                "{}(value) <= {limit}",
                context.wire_check(WireCheck::CodePointLength)
            ),
        ),
        ScalarCheck::Pattern {
            normalized,
            message,
        } => named_test(
            rule,
            message,
            &format!(
                "new RegExp({}, \"u\").test(value)",
                string_literal(normalized)
            ),
        ),
        ScalarCheck::Minimum { literal } => {
            bound_test(base, rule, BoundRule::Minimum, literal, ">=")
        }
        ScalarCheck::Maximum { literal } => {
            bound_test(base, rule, BoundRule::Maximum, literal, "<=")
        }
        ScalarCheck::ExclusiveMinimum { literal } => {
            bound_test(base, rule, BoundRule::ExclusiveMinimum, literal, ">")
        }
        ScalarCheck::ExclusiveMaximum { literal } => {
            bound_test(base, rule, BoundRule::ExclusiveMaximum, literal, "<")
        }
        ScalarCheck::MultipleOf {
            integer_step,
            message,
            ..
        } => numeric_test(
            base,
            rule,
            message,
            &format!(
                "{}(value, {})",
                context.wire_check(WireCheck::IsIntegerMultiple),
                string_literal(integer_step)
            ),
        ),
    }
}

fn bound_test(
    base: ScalarBase,
    rule: &str,
    bound: BoundRule,
    literal: &str,
    comparison: &str,
) -> String {
    numeric_test(
        base,
        rule,
        &bound_message(bound, literal),
        &format!("value {comparison} {literal}"),
    )
}

fn numeric_test(base: ScalarBase, rule: &str, message: &str, predicate_on_value: &str) -> String {
    match numeric_rule_skip(base) {
        Some(skip) => named_test(rule, message, &format!("{skip} || {predicate_on_value}")),
        None => named_test(rule, message, predicate_on_value),
    }
}

fn bound_message(rule: BoundRule, literal: &str) -> String {
    format!("Expected {} {literal}.", rule.words())
}

fn bound_message_literal(rule: BoundRule, literal: &str) -> String {
    string_literal(&bound_message(rule, literal))
}

fn named_test(rule: &str, message: &str, predicate_on_value: &str) -> String {
    format!(
        ".test({{ name: {}, message: {}, test: (value) => value === undefined || {predicate_on_value} }})",
        string_literal(rule),
        string_literal(message)
    )
}
