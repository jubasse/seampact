//! The zod validator of a planned type use, and the context a module renders it in.

use indexmap::IndexSet;
use seampact_diagnostics::InternalError;
use seampact_family_typescript::{property_key, string_literal};
use seampact_family_validators::{RulesMode, UUID_LAYOUT, WireCheck};
use seampact_json::{JsonValue, stringify_json};
use seampact_plan::validators::{
    FieldPlan, ObjectPlan, ScalarBase, ScalarCheck, ScalarPlan, StringFormat, TypePlan, UnknownKeys,
};
use seampact_target::TargetFailure;

/// The namespace a module imports the input schema validators under; validator exports end in
/// `Schema`, so none can take it.
pub const INPUT_SCHEMAS_NAMESPACE: &str = "inputSchemas";

/// How a module refers to a schema validator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaReference {
    /// By its export name, from the schema module itself.
    Bare,
    /// Through the input schemas namespace, from the operation input module.
    InputNamespace,
}

/// How a module refers to a schema validator and to a generated check, so it can import what it
/// uses, and which rules it renders.
#[derive(Debug)]
pub struct ZodRenderContext {
    /// The rules the module renders.
    pub rules: RulesMode,
    reference: SchemaReference,
    wire_checks: IndexSet<WireCheck>,
    uses_input_schemas: bool,
}

impl ZodRenderContext {
    /// A context for a module that refers to schemas as `reference` says.
    #[must_use]
    pub fn new(rules: RulesMode, reference: SchemaReference) -> Self {
        Self {
            rules,
            reference,
            wire_checks: IndexSet::new(),
            uses_input_schemas: false,
        }
    }

    /// The text that names the schema validator `export_name` in this module.
    pub fn refer_to_schema(&mut self, export_name: &str) -> String {
        match self.reference {
            SchemaReference::Bare => export_name.to_owned(),
            SchemaReference::InputNamespace => {
                self.uses_input_schemas = true;

                format!("{INPUT_SCHEMAS_NAMESPACE}.{export_name}")
            }
        }
    }

    /// Records that the module uses the generated `check` and names it.
    pub fn wire_check(&mut self, check: WireCheck) -> &'static str {
        self.wire_checks.insert(check);

        check.name()
    }

    /// The generated checks the module used, in first-use order.
    #[must_use]
    pub fn into_used(self) -> (IndexSet<WireCheck>, bool) {
        (self.wire_checks, self.uses_input_schemas)
    }
}

/// The object constructor of each unknown keys policy. Neither is refined at object level, so
/// `.extend`, `.pick`, `.omit` and `A.extend(B.shape)` work on every export (A45).
const fn object_constructor(unknown_keys: UnknownKeys) -> &'static str {
    match unknown_keys {
        UnknownKeys::Refuse => "z.strictObject",
        UnknownKeys::Strip => "z.object",
    }
}

const fn base_validator(base: ScalarBase) -> &'static str {
    match base {
        ScalarBase::String => "z.string()",
        ScalarBase::Integer => "z.int()",
        ScalarBase::Number => "z.number()",
        ScalarBase::Boolean => "z.boolean()",
    }
}

/// zod's own string formats, which report `invalid_format`: the boundary reads it as the `format`
/// rule.
fn native_format_validator(format: StringFormat, message: &str) -> String {
    match format {
        StringFormat::Uuid => format!("z.uuid({{ error: {} }})", string_literal(message)),
        StringFormat::DateTime => format!(
            "z.iso.datetime({{ offset: true, error: {} }})",
            string_literal(message)
        ),
    }
}

/// The text of an `{ ... }` object validator.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan reaches it.
pub fn object_expression(
    plan: &ObjectPlan,
    context: &mut ZodRenderContext,
) -> Result<String, TargetFailure> {
    Ok(format!(
        "{}({{\n{}\n}})",
        object_constructor(plan.unknown_keys),
        field_members(&plan.fields, context)?
    ))
}

/// The members of an object validator, one per line.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan reaches it.
pub fn field_members(
    fields: &[FieldPlan],
    context: &mut ZodRenderContext,
) -> Result<String, TargetFailure> {
    let mut members: Vec<String> = Vec::new();

    for field in fields {
        let optional = if field.optional { ".optional()" } else { "" };

        members.push(format!(
            "{}: {}{optional},",
            property_key(&field.key),
            validator_expression(&field.r#type, context)?
        ));
    }

    Ok(members.join("\n"))
}

/// The zod validator of a planned type use.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan reaches it.
pub fn validator_expression(
    plan: &TypePlan,
    context: &mut ZodRenderContext,
) -> Result<String, TargetFailure> {
    match plan {
        TypePlan::Refused | TypePlan::Nullable(_) => Err(InternalError::new(
            "codegen-zod: a refused plan reached the renderer; generate returns the plan's refusals instead.",
        )
        .into()),
        TypePlan::Unknown { nullable } => Ok(if *nullable {
            "z.unknown()".to_owned()
        } else {
            format!("z.unknown(){}", non_null_check())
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
            let items = validator_expression(items, context)?;
            let minimum = min_items.map_or_else(String::new, |count| format!(".min({count})"));
            let maximum = max_items.map_or_else(String::new, |count| format!(".max({count})"));

            Ok(format!("z.array({items}){minimum}{maximum}"))
        }
    }
}

fn enum_validator(values: &[String], open_members: bool) -> String {
    if open_members {
        return "z.string()".to_owned();
    }

    if values.is_empty() {
        return "z.never()".to_owned();
    }

    let listed = JsonValue::Array(values.iter().map(|value| JsonValue::text(value)).collect());

    format!("z.enum({})", stringify_json(&listed))
}

fn scalar_validator(plan: &ScalarPlan, context: &mut ZodRenderContext) -> String {
    if context.rules == RulesMode::Native {
        return native_scalar_validator(plan, context);
    }

    let checks: String = plan
        .checks
        .iter()
        .map(|check| scalar_check(check, context))
        .collect();

    format!("{}{checks}", base_validator(plan.base))
}

/// zod's own rules wherever zod has one: a format is the base validator, and every other check
/// but `pattern` is a method whose issue code names the contract rule. A pattern stays a
/// refinement, since zod reports a `.regex` as a format issue; the test is the same.
fn native_scalar_validator(plan: &ScalarPlan, context: &mut ZodRenderContext) -> String {
    let format = plan.checks.iter().find_map(|check| match check {
        ScalarCheck::Format { format, message } => Some((*format, message)),
        _ => None,
    });
    let base = match format {
        Some((format, message)) => native_format_validator(format, message),
        None => base_validator(plan.base).to_owned(),
    };
    let checks: String = plan
        .checks
        .iter()
        .filter(|check| !matches!(check, ScalarCheck::Format { .. }))
        .map(|check| native_scalar_check(check, context))
        .collect();

    format!("{base}{checks}")
}

fn native_scalar_check(check: &ScalarCheck, context: &mut ZodRenderContext) -> String {
    match check {
        ScalarCheck::MinLength { limit, message } => {
            format!(".min({limit}, {})", error_option(message))
        }
        ScalarCheck::MaxLength { limit, message } => {
            format!(".max({limit}, {})", error_option(message))
        }
        ScalarCheck::MultipleOf {
            literal, message, ..
        } => format!(".multipleOf({literal}, {})", error_option(message)),
        _ => scalar_check(check, context),
    }
}

fn error_option(message: &str) -> String {
    format!("{{ error: {} }}", string_literal(message))
}

fn non_null_check() -> String {
    custom_check(
        "(value) => value !== null",
        "Expected a value, not null.",
        "type",
    )
}

fn custom_check(predicate: &str, message: &str, rule: &str) -> String {
    format!(
        ".refine({predicate}, {{ error: {}, params: {{ rule: {} }} }})",
        string_literal(message),
        string_literal(rule)
    )
}

fn scalar_check(check: &ScalarCheck, context: &mut ZodRenderContext) -> String {
    let rule = check.rule();

    match check {
        ScalarCheck::Format {
            format: StringFormat::Uuid,
            message,
        } => format!(
            ".regex(/{UUID_LAYOUT}/, {{ error: {} }})",
            string_literal(message)
        ),
        ScalarCheck::Format {
            format: StringFormat::DateTime,
            message,
        } => custom_check(context.wire_check(WireCheck::IsDateTime), message, rule),
        ScalarCheck::MinLength { limit, message } => custom_check(
            &format!(
                "(value) => {}(value) >= {limit}",
                context.wire_check(WireCheck::CodePointLength)
            ),
            message,
            rule,
        ),
        ScalarCheck::MaxLength { limit, message } => custom_check(
            &format!(
                "(value) => {}(value) <= {limit}",
                context.wire_check(WireCheck::CodePointLength)
            ),
            message,
            rule,
        ),
        ScalarCheck::Pattern {
            normalized,
            message,
        } => custom_check(
            &format!(
                "(value) => new RegExp({}, \"u\").test(value)",
                string_literal(normalized)
            ),
            message,
            rule,
        ),
        ScalarCheck::Minimum { literal } => format!(".gte({literal})"),
        ScalarCheck::Maximum { literal } => format!(".lte({literal})"),
        ScalarCheck::ExclusiveMinimum { literal } => format!(".gt({literal})"),
        ScalarCheck::ExclusiveMaximum { literal } => format!(".lt({literal})"),
        ScalarCheck::MultipleOf {
            integer_step,
            message,
            ..
        } => custom_check(
            &format!(
                "(value) => {}(value, {})",
                context.wire_check(WireCheck::IsIntegerMultiple),
                string_literal(integer_step)
            ),
            message,
            rule,
        ),
    }
}

#[cfg(test)]
mod tests {
    use seampact_plan::validators::{ScalarPlan, StringFormat};

    use super::*;

    fn context(rules: RulesMode) -> ZodRenderContext {
        ZodRenderContext::new(rules, SchemaReference::Bare)
    }

    fn string_with(check: ScalarCheck) -> TypePlan {
        TypePlan::Scalar(ScalarPlan {
            base: ScalarBase::String,
            checks: vec![check],
        })
    }

    fn expression(plan: &TypePlan, rules: RulesMode) -> String {
        validator_expression(plan, &mut context(rules)).unwrap()
    }

    #[test]
    fn an_opaque_value_refuses_null_unless_it_is_nullable() {
        let rules = RulesMode::Native;

        assert_eq!(
            expression(&TypePlan::Unknown { nullable: true }, rules),
            "z.unknown()"
        );
        assert_eq!(
            expression(&TypePlan::Unknown { nullable: false }, rules),
            r#"z.unknown().refine((value) => value !== null, { error: "Expected a value, not null.", params: { rule: "type" } })"#
        );
    }

    #[test]
    fn an_enum_is_never_when_empty_and_any_string_when_open() {
        let values = vec!["open".to_owned(), "done".to_owned()];
        let closed = |values: Vec<String>| TypePlan::Enum {
            values,
            open_members: false,
        };

        assert_eq!(
            expression(&closed(values.clone()), RulesMode::Native),
            r#"z.enum(["open","done"])"#
        );
        assert_eq!(
            expression(&closed(Vec::new()), RulesMode::Native),
            "z.never()"
        );
        assert_eq!(
            expression(
                &TypePlan::Enum {
                    values,
                    open_members: true
                },
                RulesMode::Native
            ),
            "z.string()"
        );
    }

    #[test]
    fn an_array_writes_the_bounds_it_has() {
        let items = Box::new(string_with(ScalarCheck::Minimum {
            literal: "0".to_owned(),
        }));
        let array = |min_items, max_items| TypePlan::Array {
            items: items.clone(),
            min_items,
            max_items,
        };

        assert_eq!(
            expression(&array(Some(1), Some(5)), RulesMode::Native),
            "z.array(z.string().gte(0)).min(1).max(5)"
        );
        assert_eq!(
            expression(&array(None, Some(0)), RulesMode::Native),
            "z.array(z.string().gte(0)).max(0)"
        );
    }

    #[test]
    fn a_format_is_the_base_in_native_rules_and_a_check_in_consistent_rules() {
        let uuid = string_with(ScalarCheck::Format {
            format: StringFormat::Uuid,
            message: "Bad id.".to_owned(),
        });

        assert_eq!(
            expression(&uuid, RulesMode::Native),
            r#"z.uuid({ error: "Bad id." })"#
        );
        assert_eq!(
            expression(&uuid, RulesMode::SeampactConsistent),
            format!(r#"z.string().regex(/{UUID_LAYOUT}/, {{ error: "Bad id." }})"#)
        );
    }

    #[test]
    fn a_length_counts_code_points_through_the_generated_check_in_consistent_rules() {
        let length = string_with(ScalarCheck::MinLength {
            limit: 2,
            message: "Too short.".to_owned(),
        });
        let mut consistent = context(RulesMode::SeampactConsistent);

        assert_eq!(
            validator_expression(&length, &mut consistent).unwrap(),
            r#"z.string().refine((value) => codePointLength(value) >= 2, { error: "Too short.", params: { rule: "minLength" } })"#
        );
        assert_eq!(
            expression(&length, RulesMode::Native),
            r#"z.string().min(2, { error: "Too short." })"#
        );

        let (wire_checks, _) = consistent.into_used();

        assert_eq!(wire_checks.len(), 1);
    }

    #[test]
    fn a_refused_plan_reaching_the_renderer_is_an_internal_failure() {
        let failure = validator_expression(&TypePlan::Refused, &mut context(RulesMode::Native));

        assert!(matches!(failure, Err(TargetFailure::Internal(_))));
    }

    #[test]
    fn an_object_writes_its_policy_its_keys_and_its_optional_members() {
        let object = |unknown_keys| ObjectPlan {
            unknown_keys,
            fields: vec![
                FieldPlan {
                    key: "title".to_owned(),
                    r#type: TypePlan::Unknown { nullable: true },
                    optional: false,
                },
                FieldPlan {
                    key: "due-date".to_owned(),
                    r#type: TypePlan::Unknown { nullable: true },
                    optional: true,
                },
            ],
        };
        let mut rendering = context(RulesMode::Native);

        assert_eq!(
            object_expression(&object(UnknownKeys::Refuse), &mut rendering).unwrap(),
            "z.strictObject({\ntitle: z.unknown(),\n\"due-date\": z.unknown().optional(),\n})"
        );
        assert!(
            object_expression(&object(UnknownKeys::Strip), &mut rendering)
                .unwrap()
                .starts_with("z.object({")
        );
    }
}
