//! The decorated field of a DTO class, and the context a module renders it in.

use seampact_diagnostics::InternalError;
use seampact_family_typescript::{literal_union, property_key, string_literal};
use seampact_family_validators::RulesMode;
use seampact_json::{JsonValue, stringify_json};
use seampact_plan::validators::{
    FieldPlan, ScalarBase, ScalarCheck, ScalarPlan, StringFormat, TypePlan,
};
use seampact_target::TargetFailure;

use crate::layout::{CONSTRAINTS_IMPORT, dto_class_name, input_dtos_import};
use crate::library_imports::LibraryImports;

/// The namespace of the copied constraints in the generated code.
const CONTRACT: &str = CONSTRAINTS_IMPORT.name;

/// How a module refers to a DTO class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DtoReference {
    /// By its class name, from the DTO module itself.
    Bare,
    /// Through the input DTOs namespace, from the operation input module.
    InputNamespace,
}

/// How a module refers to a DTO class and records the library names its decorators use, so it
/// imports them, and which rules it renders.
#[derive(Debug)]
pub struct DtoRenderContext {
    /// The rules the module renders.
    pub rules: RulesMode,
    reference: DtoReference,
    imports: LibraryImports,
    uses_input_dtos: bool,
}

impl DtoRenderContext {
    /// A context for a module that refers to DTO classes as `reference` says.
    #[must_use]
    pub fn new(rules: RulesMode, reference: DtoReference) -> Self {
        Self {
            rules,
            reference,
            imports: LibraryImports::default(),
            uses_input_dtos: false,
        }
    }

    /// The text that names the DTO class of the validator `validator_export_name`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when the name does not end in `Schema`.
    pub fn refer_to_dto(&mut self, validator_export_name: &str) -> Result<String, TargetFailure> {
        let class_name = dto_class_name(validator_export_name)?;

        match self.reference {
            DtoReference::Bare => Ok(class_name),
            DtoReference::InputNamespace => {
                self.uses_input_dtos = true;

                Ok(format!("{}.{class_name}", input_dtos_import().name))
            }
        }
    }

    /// Records that the module uses `name` of class-validator and names it.
    pub fn validator(&mut self, name: &'static str) -> &'static str {
        self.imports.validator(name)
    }

    /// Records that the module uses `name` of class-transformer and names it.
    pub fn transformer(&mut self, name: &'static str) -> &'static str {
        self.imports.transformer(name)
    }

    /// Whether the module referred to a DTO class through the input namespace.
    #[must_use]
    pub const fn uses_input_dtos(&self) -> bool {
        self.uses_input_dtos
    }

    /// The import lines of the library names the module used.
    #[must_use]
    pub fn import_lines(&self) -> String {
        self.imports.import_lines()
    }
}

/// The class-validator decorator that checks a scalar's base type, and its options.
const fn base_decorator(base: ScalarBase) -> (&'static str, &'static str) {
    match base {
        ScalarBase::String => ("IsString", ""),
        ScalarBase::Integer => ("IsInt", ""),
        ScalarBase::Number => ("IsNumber", "{ allowNaN: false, allowInfinity: false }"),
        ScalarBase::Boolean => ("IsBoolean", ""),
    }
}

const fn base_type(base: ScalarBase) -> &'static str {
    match base {
        ScalarBase::String => "string",
        ScalarBase::Integer | ScalarBase::Number => "number",
        ScalarBase::Boolean => "boolean",
    }
}

/// A decorated class field. An optional field skips its checks when absent; `null` is still
/// checked.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a refused plan or a list of lists reaches it.
pub fn field_declaration(
    field: &FieldPlan,
    context: &mut DtoRenderContext,
) -> Result<String, TargetFailure> {
    let mut lines: Vec<String> = Vec::new();

    if field.optional {
        lines.push(format!("@{CONTRACT}.ValidateIfPresent()"));
    }

    lines.extend(open_type_presence(field));
    lines.extend(type_decorators(&field.r#type, context)?);

    let marker = if field.optional { "?" } else { "!" };

    lines.push(format!(
        "{}{marker}: {};",
        property_key(&field.key),
        type_text(&field.r#type, context)?
    ));

    Ok(lines.join("\n"))
}

fn open_type_presence(field: &FieldPlan) -> Vec<String> {
    if matches!(field.r#type, TypePlan::Unknown { .. }) && !field.optional {
        return vec![format!("@{CONTRACT}.Present()")];
    }

    Vec::new()
}

/// A member that holds a nested DTO class.
pub fn nested_dto_declaration(
    key: &str,
    class_name: &str,
    context: &mut DtoRenderContext,
) -> String {
    let mut lines = nested_dto_decorators(class_name, context);

    lines.push(format!("{}!: {class_name};", property_key(key)));

    lines.join("\n")
}

fn type_decorators(
    plan: &TypePlan,
    context: &mut DtoRenderContext,
) -> Result<Vec<String>, TargetFailure> {
    match plan {
        TypePlan::Refused | TypePlan::Nullable(_) => Err(refused_plan_reached()),
        TypePlan::Unknown { nullable } => {
            let mut decorators = vec![format!("@{}()", context.validator("Allow"))];

            if !nullable {
                decorators.push(format!("@{CONTRACT}.NotNull()"));
            }

            Ok(decorators)
        }
        TypePlan::Schema { export_name, .. } => {
            let class_name = context.refer_to_dto(export_name)?;

            Ok(nested_dto_decorators(&class_name, context))
        }
        TypePlan::Enum {
            values,
            open_members,
        } => {
            if *open_members {
                return Ok(vec![format!("@{}()", context.validator("IsString"))]);
            }

            Ok(vec![format!(
                "@{}({})",
                context.validator("IsIn"),
                json_text_list(values)
            )])
        }
        TypePlan::Scalar(scalar) => Ok(scalar_decorators(scalar, context)),
        TypePlan::Array {
            items,
            min_items,
            max_items,
        } => {
            let mut decorators = vec![format!("@{}()", context.validator("IsArray"))];

            if let Some(count) = min_items {
                decorators.push(format!("@{}({count})", context.validator("ArrayMinSize")));
            }

            if let Some(count) = max_items {
                decorators.push(format!("@{}({count})", context.validator("ArrayMaxSize")));
            }

            decorators.extend(item_decorators(items, context)?);

            Ok(decorators)
        }
    }
}

fn nested_dto_decorators(class_name: &str, context: &mut DtoRenderContext) -> Vec<String> {
    vec![
        format!("@{}()", context.validator("IsObject")),
        format!("@{}()", context.validator("ValidateNested")),
        format!("@{}(() => {class_name})", context.transformer("Type")),
    ]
}

fn item_decorators(
    items: &TypePlan,
    context: &mut DtoRenderContext,
) -> Result<Vec<String>, TargetFailure> {
    match items {
        TypePlan::Refused | TypePlan::Nullable(_) => Err(refused_plan_reached()),
        TypePlan::Unknown { nullable } => {
            if *nullable {
                return Ok(Vec::new());
            }

            Ok(vec![format!(
                "@{CONTRACT}.ArrayItems([{CONTRACT}.notNullCheck()])"
            )])
        }
        TypePlan::Schema { export_name, .. } => {
            let class_name = context.refer_to_dto(export_name)?;

            Ok(vec![
                format!("@{CONTRACT}.ArrayItems([{CONTRACT}.objectTypeCheck()])"),
                format!("@{}({{ each: true }})", context.validator("ValidateNested")),
                format!("@{}(() => {class_name})", context.transformer("Type")),
            ])
        }
        TypePlan::Enum {
            values,
            open_members,
        } => {
            let check = if *open_members {
                format!("{CONTRACT}.scalarTypeCheck(\"string\")")
            } else {
                format!("{CONTRACT}.enumCheck({})", json_text_list(values))
            };

            Ok(vec![format!("@{CONTRACT}.ArrayItems([{check}])")])
        }
        TypePlan::Scalar(scalar) => {
            let mut checks = vec![format!(
                "{CONTRACT}.scalarTypeCheck({})",
                string_literal(base_name(scalar.base))
            )];

            if scalar.base == ScalarBase::Integer {
                checks.push(format!("...{CONTRACT}.safeIntegerChecks()"));
            }

            checks.extend(scalar.checks.iter().map(item_check));

            Ok(vec![format!(
                "@{CONTRACT}.ArrayItems([{}])",
                checks.join(", ")
            )])
        }
        TypePlan::Array { .. } => Err(InternalError::new(
            "codegen-class-validator: a list of lists reached the renderer; generate refuses it by name first.",
        )
        .into()),
    }
}

/// The base as the plan names it in a check.
const fn base_name(base: ScalarBase) -> &'static str {
    match base {
        ScalarBase::String => "string",
        ScalarBase::Integer => "integer",
        ScalarBase::Number => "number",
        ScalarBase::Boolean => "boolean",
    }
}

fn scalar_decorators(plan: &ScalarPlan, context: &mut DtoRenderContext) -> Vec<String> {
    let (name, options) = base_decorator(plan.base);
    let mut decorators = vec![format!("@{}({options})", context.validator(name))];

    if plan.base == ScalarBase::Integer {
        decorators.push(format!("@{CONTRACT}.SafeInteger()"));
    }

    for check in &plan.checks {
        decorators.push(if context.rules == RulesMode::Native {
            native_check_decorator(check, context)
        } else {
            scalar_check_decorator(check, context)
        });
    }

    decorators
}

fn scalar_check_decorator(check: &ScalarCheck, context: &mut DtoRenderContext) -> String {
    match check {
        ScalarCheck::Format { format, message } => format!(
            "@{CONTRACT}.Format({}, {})",
            string_literal(format_name(*format)),
            string_literal(message)
        ),
        ScalarCheck::MinLength { limit, message } => {
            format!(
                "@{CONTRACT}.MinLength({limit}, {})",
                string_literal(message)
            )
        }
        ScalarCheck::MaxLength { limit, message } => {
            format!(
                "@{CONTRACT}.MaxLength({limit}, {})",
                string_literal(message)
            )
        }
        ScalarCheck::Pattern {
            normalized,
            message,
        } => format!(
            "@{}(new RegExp({}, \"u\"), {{ message: {} }})",
            context.validator("Matches"),
            string_literal(normalized),
            string_literal(message)
        ),
        ScalarCheck::Minimum { literal } => format!("@{CONTRACT}.Minimum({literal})"),
        ScalarCheck::Maximum { literal } => format!("@{CONTRACT}.Maximum({literal})"),
        ScalarCheck::ExclusiveMinimum { literal } => {
            format!("@{CONTRACT}.ExclusiveMinimum({literal})")
        }
        ScalarCheck::ExclusiveMaximum { literal } => {
            format!("@{CONTRACT}.ExclusiveMaximum({literal})")
        }
        ScalarCheck::MultipleOf {
            integer_step,
            message,
            ..
        } => format!(
            "@{CONTRACT}.MultipleOf({}, {})",
            string_literal(integer_step),
            string_literal(message)
        ),
    }
}

/// The format as the plan names it in a check.
const fn format_name(format: StringFormat) -> &'static str {
    match format {
        StringFormat::Uuid => "uuid",
        StringFormat::DateTime => "date-time",
    }
}

fn native_check_decorator(check: &ScalarCheck, context: &mut DtoRenderContext) -> String {
    match check {
        ScalarCheck::Format {
            format: StringFormat::Uuid,
            message,
        } => format!(
            "@{}(\"all\", {})",
            context.validator("IsUUID"),
            message_option(message)
        ),
        ScalarCheck::Format {
            format: StringFormat::DateTime,
            message,
        } => format!(
            "@{}({})",
            context.validator("IsRFC3339"),
            message_option(message)
        ),
        ScalarCheck::MinLength { limit, message } => format!(
            "@{}({limit}, {})",
            context.validator("MinLength"),
            message_option(message)
        ),
        ScalarCheck::MaxLength { limit, message } => format!(
            "@{}({limit}, {})",
            context.validator("MaxLength"),
            message_option(message)
        ),
        ScalarCheck::Minimum { literal } => format!("@{}({literal})", context.validator("Min")),
        ScalarCheck::Maximum { literal } => format!("@{}({literal})", context.validator("Max")),
        ScalarCheck::MultipleOf {
            integer_step,
            message,
            ..
        } => format!(
            "@{}({integer_step}, {})",
            context.validator("IsDivisibleBy"),
            message_option(message)
        ),
        _ => scalar_check_decorator(check, context),
    }
}

fn message_option(message: &str) -> String {
    format!("{{ message: {} }}", string_literal(message))
}

fn item_check(check: &ScalarCheck) -> String {
    match check {
        ScalarCheck::Format { format, message } => format!(
            "{CONTRACT}.formatCheck({}, {})",
            string_literal(format_name(*format)),
            string_literal(message)
        ),
        ScalarCheck::MinLength { limit, message } => {
            format!(
                "{CONTRACT}.minLengthCheck({limit}, {})",
                string_literal(message)
            )
        }
        ScalarCheck::MaxLength { limit, message } => {
            format!(
                "{CONTRACT}.maxLengthCheck({limit}, {})",
                string_literal(message)
            )
        }
        ScalarCheck::Pattern {
            normalized,
            message,
        } => format!(
            "{CONTRACT}.patternCheck({}, {})",
            string_literal(normalized),
            string_literal(message)
        ),
        ScalarCheck::Minimum { literal } => format!("{CONTRACT}.minimumCheck({literal})"),
        ScalarCheck::Maximum { literal } => format!("{CONTRACT}.maximumCheck({literal})"),
        ScalarCheck::ExclusiveMinimum { literal } => {
            format!("{CONTRACT}.exclusiveMinimumCheck({literal})")
        }
        ScalarCheck::ExclusiveMaximum { literal } => {
            format!("{CONTRACT}.exclusiveMaximumCheck({literal})")
        }
        ScalarCheck::MultipleOf {
            integer_step,
            message,
            ..
        } => format!(
            "{CONTRACT}.multipleOfCheck({}, {})",
            string_literal(integer_step),
            string_literal(message)
        ),
    }
}

fn type_text(plan: &TypePlan, context: &mut DtoRenderContext) -> Result<String, TargetFailure> {
    match plan {
        TypePlan::Refused | TypePlan::Nullable(_) => Err(refused_plan_reached()),
        TypePlan::Unknown { .. } => Ok("unknown".to_owned()),
        TypePlan::Schema { export_name, .. } => context.refer_to_dto(export_name),
        TypePlan::Enum { values, .. } => Ok(literal_union(values)),
        TypePlan::Scalar(scalar) => Ok(base_type(scalar.base).to_owned()),
        TypePlan::Array { items, .. } => Ok(format!("Array<{}>", type_text(items, context)?)),
    }
}

/// The JSON text of a list of strings, as `JSON.stringify` writes it.
pub fn json_text_list(values: &[String]) -> String {
    let listed = JsonValue::Array(values.iter().map(|value| JsonValue::text(value)).collect());

    stringify_json(&listed)
}

fn refused_plan_reached() -> TargetFailure {
    InternalError::new(
        "codegen-class-validator: a refused plan reached the renderer; generate returns the plan's refusals instead.",
    )
    .into()
}

#[cfg(test)]
mod tests {
    use seampact_plan::validators::ScalarPlan;

    use super::*;

    fn field(key: &str, plan: TypePlan, optional: bool) -> FieldPlan {
        FieldPlan {
            key: key.to_owned(),
            r#type: plan,
            optional,
        }
    }

    fn declaration(field: &FieldPlan, rules: RulesMode) -> String {
        field_declaration(field, &mut DtoRenderContext::new(rules, DtoReference::Bare)).unwrap()
    }

    #[test]
    fn an_optional_member_skips_its_checks_when_absent_and_an_opaque_required_one_must_be_present()
    {
        let opaque = TypePlan::Unknown { nullable: false };

        assert_eq!(
            declaration(&field("data", opaque.clone(), true), RulesMode::Native),
            "@contract.ValidateIfPresent()\n@Allow()\n@contract.NotNull()\ndata?: unknown;"
        );
        assert_eq!(
            declaration(&field("data", opaque, false), RulesMode::Native),
            "@contract.Present()\n@Allow()\n@contract.NotNull()\ndata!: unknown;"
        );
        assert_eq!(
            declaration(
                &field("data", TypePlan::Unknown { nullable: true }, false),
                RulesMode::Native
            ),
            "@contract.Present()\n@Allow()\ndata!: unknown;"
        );
    }

    #[test]
    fn an_enum_is_a_union_of_its_values_and_never_when_empty() {
        let enum_field = |values: Vec<String>| {
            field(
                "state",
                TypePlan::Enum {
                    values,
                    open_members: false,
                },
                false,
            )
        };

        assert_eq!(
            declaration(
                &enum_field(vec!["open".to_owned(), "done".to_owned()]),
                RulesMode::Native
            ),
            "@IsIn([\"open\",\"done\"])\nstate!: \"open\" | \"done\";"
        );
        assert!(
            declaration(&enum_field(Vec::new()), RulesMode::Native).ends_with("state!: never;")
        );
    }

    #[test]
    fn an_integer_list_checks_each_item_through_the_contract_with_the_safe_range() {
        let integers = TypePlan::Array {
            items: Box::new(TypePlan::Scalar(ScalarPlan {
                base: ScalarBase::Integer,
                checks: vec![ScalarCheck::Minimum {
                    literal: "1".to_owned(),
                }],
            })),
            min_items: Some(1),
            max_items: Some(9),
        };

        assert_eq!(
            declaration(&field("ids", integers, false), RulesMode::Native),
            concat!(
                "@IsArray()\n@ArrayMinSize(1)\n@ArrayMaxSize(9)\n",
                "@contract.ArrayItems([contract.scalarTypeCheck(\"integer\"), ",
                "...contract.safeIntegerChecks(), contract.minimumCheck(1)])\n",
                "ids!: Array<number>;"
            )
        );
    }

    #[test]
    fn a_list_of_lists_reaching_the_renderer_is_an_internal_failure() {
        let nested = TypePlan::Array {
            items: Box::new(TypePlan::Array {
                items: Box::new(TypePlan::Unknown { nullable: true }),
                min_items: None,
                max_items: None,
            }),
            min_items: None,
            max_items: None,
        };
        let mut context = DtoRenderContext::new(RulesMode::Native, DtoReference::Bare);

        assert!(matches!(
            field_declaration(&field("grid", nested, false), &mut context),
            Err(TargetFailure::Internal(_))
        ));
    }

    #[test]
    fn a_format_and_a_length_use_the_library_in_native_rules_and_the_contract_otherwise() {
        let text = TypePlan::Scalar(ScalarPlan {
            base: ScalarBase::String,
            checks: vec![
                ScalarCheck::Format {
                    format: StringFormat::Uuid,
                    message: "Bad id.".to_owned(),
                },
                ScalarCheck::MaxLength {
                    limit: 3,
                    message: "Too long.".to_owned(),
                },
            ],
        });

        assert_eq!(
            declaration(&field("id", text.clone(), false), RulesMode::Native),
            "@IsString()\n@IsUUID(\"all\", { message: \"Bad id.\" })\n@MaxLength(3, { message: \"Too long.\" })\nid!: string;"
        );
        assert_eq!(
            declaration(&field("id", text, false), RulesMode::SeampactConsistent),
            "@IsString()\n@contract.Format(\"uuid\", \"Bad id.\")\n@contract.MaxLength(3, \"Too long.\")\nid!: string;"
        );
    }

    #[test]
    fn a_nested_schema_is_a_validated_object_typed_through_the_transformer() {
        let nested = TypePlan::Schema {
            schema_id: seampact_ir::SchemaId::from_static("Task"),
            export_name: "TaskSchema".to_owned(),
        };

        assert_eq!(
            declaration(&field("task", nested, false), RulesMode::Native),
            "@IsObject()\n@ValidateNested()\n@Type(() => TaskDto)\ntask!: TaskDto;"
        );
    }
}
