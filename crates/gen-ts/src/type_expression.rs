//! A type use as a TypeScript type, and the context every module writes it in.

use seampact_family_typescript::require_name;
use seampact_ir::{
    ContractIr, KnownTypeUseRef, RefTypeUse, ScalarType, ScalarTypeUse, TypeUse, UnknownKeysPolicy,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, TargetFailure, refuse_inconsistent_ir,
    refuse_not_generated_yet, refuse_unknown_value_at,
};

use crate::layout::{SCHEMAS_NAMESPACE, TypesLayout};
use crate::refusal_code;

/// Stands in for a refused form; the target writes no file once any form is refused.
pub const REFUSED_TYPE: &str = "never";

/// The string formats the TypeScript type is a plain `string` for (ADR 0003 section 8: a
/// JavaScript `Date` keeps milliseconds only, so `date-time` stays a string).
const STRING_FORMATS: &[&str] = &["uuid", "date-time"];

/// How a module refers to a schema or enum type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedTypeStyle {
    /// By its bare name: the schemas module.
    Bare,
    /// Through the schemas namespace import: the operation modules.
    ThroughNamespace,
}

/// What a module needs to write a type use: the IR, the planned names, where refusals go, and how
/// it refers to a schema or enum type.
#[derive(Debug)]
pub struct TypeContext<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The planned names.
    pub layout: &'run TypesLayout,
    /// The refusals of the run, in the order they are found.
    pub refusals: &'run mut Vec<Refusal>,
    named_type_style: NamedTypeStyle,
    is_namespace_used: bool,
}

impl<'run> TypeContext<'run> {
    /// A context that refers to named types in `named_type_style`.
    #[must_use]
    pub fn new(
        ir: &'run ContractIr,
        layout: &'run TypesLayout,
        refusals: &'run mut Vec<Refusal>,
        named_type_style: NamedTypeStyle,
    ) -> Self {
        Self {
            ir,
            layout,
            refusals,
            named_type_style,
            is_namespace_used: false,
        }
    }

    /// The text that names the type `type_name` in this module; through the namespace it marks the
    /// namespace import as needed.
    pub fn refer_to_named_type(&mut self, type_name: &str) -> String {
        match self.named_type_style {
            NamedTypeStyle::Bare => type_name.to_owned(),
            NamedTypeStyle::ThroughNamespace => {
                self.is_namespace_used = true;

                format!("{SCHEMAS_NAMESPACE}.{type_name}")
            }
        }
    }

    /// Whether a type was referred to through the namespace.
    #[must_use]
    pub const fn is_namespace_used(&self) -> bool {
        self.is_namespace_used
    }
}

/// The TypeScript type of a property, item, body or parameter.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout lacks a name of the IR it was planned from.
pub fn type_expression(
    type_use: &TypeUse,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
        context.refusals.push(refuse_unknown_value_at(
            &location.below(&["kind"]),
            type_use.tag(),
        ));

        return Ok(REFUSED_TYPE.to_owned());
    };

    if is_nullable_type(&known) {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::TypeNullable,
            "A nullable type",
            &location.below(&["nullable"]),
        ));
    }

    match known {
        KnownTypeUseRef::Ref(ref_type) => ref_expression(ref_type, location, context),
        KnownTypeUseRef::Opaque(_) => Ok("unknown".to_owned()),
        KnownTypeUseRef::File(_) => {
            context.refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::TypeFile,
                "A file type",
                location,
            ));

            Ok(REFUSED_TYPE.to_owned())
        }
        KnownTypeUseRef::Enum(enum_type) => enum_expression(
            enum_type.r#enum.as_str(),
            enum_type.narrowed_to.is_some(),
            location,
            context,
        ),
        KnownTypeUseRef::Scalar(scalar_type) => {
            Ok(scalar_expression(scalar_type, location, context))
        }
        KnownTypeUseRef::Array(array_type) => {
            let items = type_expression(&array_type.items, &location.below(&["items"]), context)?;

            Ok(format!("{items}[]"))
        }
    }
}

/// The type of the schema `schema_id`, as this module refers to it.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout lacks a name of the IR it was planned from.
pub fn schema_type_reference(
    schema_id: &str,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    if !context.ir.schemas.contains_key(schema_id) {
        context.refusals.push(refuse_inconsistent_ir(
            refusal_code::SCHEMA_REF_UNRESOLVED,
            &format!("The schema '{schema_id}' is not declared"),
            location,
        ));

        return Ok(REFUSED_TYPE.to_owned());
    }

    let type_name = require_name(&context.layout.schema_type_names, schema_id)?.clone();

    Ok(context.refer_to_named_type(&type_name))
}

/// Whether the type use carries `nullable: true`; an opaque value is typed `unknown`, which holds
/// null already.
fn is_nullable_type(type_use: &KnownTypeUseRef<'_>) -> bool {
    let nullable = match type_use {
        KnownTypeUseRef::Ref(ref_type) => ref_type.nullable,
        KnownTypeUseRef::File(file_type) => file_type.nullable,
        KnownTypeUseRef::Enum(enum_type) => enum_type.nullable,
        KnownTypeUseRef::Scalar(scalar_type) => scalar_type.nullable,
        KnownTypeUseRef::Array(array_type) => array_type.nullable,
        KnownTypeUseRef::Opaque(_) => None,
    };

    nullable == Some(true)
}

fn ref_expression(
    type_use: &RefTypeUse,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    let policy = type_use
        .unknown_keys
        .as_ref()
        .map(|unknown_keys| &unknown_keys.policy);
    let policy_location = location.below(&["unknownKeys", "policy"]);

    match policy {
        Some(policy @ (UnknownKeysPolicy::Ignore | UnknownKeysPolicy::Keep)) => {
            let form = if *policy == UnknownKeysPolicy::Ignore {
                NotGeneratedForm::UnknownKeysIgnore
            } else {
                NotGeneratedForm::UnknownKeysKeep
            };

            context.refusals.push(refuse_not_generated_yet(
                form,
                &format!("The unknown keys policy '{}'", policy.as_str()),
                &policy_location,
            ));
        }
        Some(UnknownKeysPolicy::Unknown(value)) => context
            .refusals
            .push(refuse_unknown_value_at(&policy_location, value.as_str())),
        Some(UnknownKeysPolicy::Refuse) | None => {}
    }

    schema_type_reference(
        type_use.schema.as_str(),
        &location.below(&["schema"]),
        context,
    )
}

fn enum_expression(
    enum_id: &str,
    is_narrowed: bool,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    if is_narrowed {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::EnumNarrowedTo,
            "A narrowed enum",
            &location.below(&["narrowedTo"]),
        ));
    }

    if !context.ir.enums.contains_key(enum_id) {
        context.refusals.push(refuse_inconsistent_ir(
            refusal_code::ENUM_REF_UNRESOLVED,
            &format!("The enum '{enum_id}' is not declared"),
            &location.below(&["enum"]),
        ));

        return Ok(REFUSED_TYPE.to_owned());
    }

    let type_name = require_name(&context.layout.enum_type_names, enum_id)?.clone();

    Ok(context.refer_to_named_type(&type_name))
}

fn scalar_expression(
    type_use: &ScalarTypeUse,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> String {
    if let Some(scalar) = &type_use.scalar {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ScalarNamed,
            &format!("The named format '{scalar}'"),
            &location.below(&["scalar"]),
        ));
    }

    if type_use.content.is_some() {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ScalarContent,
            "A JSON text field",
            &location.below(&["content"]),
        ));
    }

    if let Some(format) = &type_use.format
        && !(type_use.r#type == ScalarType::String && STRING_FORMATS.contains(&format.as_str()))
    {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ScalarFormat,
            &format!("The format '{format}' of a {}", type_use.r#type),
            &location.below(&["format"]),
        ));
    }

    let scalar_type = match &type_use.r#type {
        ScalarType::String => "string",
        ScalarType::Integer | ScalarType::Number => "number",
        ScalarType::Boolean => "boolean",
        ScalarType::Unknown(value) => {
            context.refusals.push(refuse_unknown_value_at(
                &location.below(&["type"]),
                value.as_str(),
            ));

            return REFUSED_TYPE.to_owned();
        }
    };

    scalar_type.to_owned()
}
