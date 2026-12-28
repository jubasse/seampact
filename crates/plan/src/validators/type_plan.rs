//! What every validator library checks for one type use, whatever its syntax.

use seampact_ir::{
    ContractIr, EnumTypeUse, KnownTypeUseRef, RefTypeUse, SchemaId, TypeUse, UnknownKeysPolicy,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, TargetFailure, refuse_inconsistent_ir,
    refuse_not_generated_yet, refuse_unknown_value_at, require_name,
};

use crate::validators::ValidatorsLayout;
use crate::validators::scalar_plan::scalar_plan;
use crate::{SchemaDirection, refusal_code, refuse_undeclared_enum, refuse_undeclared_schema};

/// The plan of a property, item, body or parameter: the kind, each check under its contract rule
/// name with the message it reports, and a refused form as [`TypePlan::Refused`] once its refusal
/// is recorded. A plan with a refusal is never rendered. No value is coerced: query and header
/// values arrive decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypePlan {
    /// A form refused where the walk met it.
    Refused,
    /// An opaque value: any JSON value, `null` only when nullable (ADR 0003 section 2).
    Unknown {
        /// Whether `null` is accepted.
        nullable: bool,
    },
    /// A reference to a schema validator of the same direction module.
    Schema {
        /// The referenced schema.
        schema_id: SchemaId,
        /// Its validator export in the layout.
        export_name: String,
    },
    /// An enum's values. An output enum keeps an unknown member (ADR 0003 section 4):
    /// `open_members` makes the validators accept any string.
    Enum {
        /// The declared values, in declaration order.
        values: Vec<String>,
        /// Whether any string is accepted: true in the output direction.
        open_members: bool,
    },
    /// An array of one item plan.
    Array {
        /// The plan of each item.
        items: Box<TypePlan>,
        /// The contract's `minItems`, when written.
        min_items: Option<i64>,
        /// The contract's `maxItems`, when written.
        max_items: Option<i64>,
    },
    /// A scalar with its checks.
    Scalar(ScalarPlan),
    /// A value that may be `null`, planned only for a target that writes
    /// [`NotGeneratedForm::TypeNullable`]. An opaque value tells it itself.
    Nullable(Box<TypePlan>),
}

/// The JSON type a scalar validator starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScalarBase {
    /// `string`.
    String,
    /// `integer`.
    Integer,
    /// `number`.
    Number,
    /// `boolean`.
    Boolean,
}

impl ScalarBase {
    /// The JSON type name the base is written as.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Integer => "integer",
            Self::Number => "number",
            Self::Boolean => "boolean",
        }
    }
}

/// A scalar's base type and its checks, format checks first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScalarPlan {
    /// The base type.
    pub base: ScalarBase,
    /// The checks, in the order a validator applies them.
    pub checks: Vec<ScalarCheck>,
}

/// A string format every validator checks itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StringFormat {
    /// `uuid`: the `8-4-4-4-12` hex layout of ADR 0003 section 8.
    Uuid,
    /// `date-time`: RFC 3339 with a time offset.
    DateTime,
}

impl StringFormat {
    /// The format name as a JSON Schema `format` keyword writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Uuid => "uuid",
            Self::DateTime => "date-time",
        }
    }
}

/// One check of a scalar, one variant per contract rule. A string length counts Unicode code
/// points (ADR 0003 section 1); a bound is the exact decimal literal of the contract, which a
/// JavaScript number reads back unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScalarCheck {
    /// `format`.
    Format {
        /// The format.
        format: StringFormat,
        /// The issue message.
        message: String,
    },
    /// `minLength`, in code points.
    MinLength {
        /// The least length.
        limit: i64,
        /// The issue message.
        message: String,
    },
    /// `maxLength`, in code points.
    MaxLength {
        /// The greatest length.
        limit: i64,
        /// The issue message.
        message: String,
    },
    /// `pattern`.
    Pattern {
        /// The normalised pattern: ECMAScript `u` syntax with no engine-dependent construct left
        /// (ADR 0003 section 9).
        normalized: String,
        /// The issue message.
        message: String,
    },
    /// `minimum`.
    Minimum {
        /// The contract's decimal literal.
        literal: String,
    },
    /// `maximum`.
    Maximum {
        /// The contract's decimal literal.
        literal: String,
    },
    /// `exclusiveMinimum`.
    ExclusiveMinimum {
        /// The contract's decimal literal.
        literal: String,
    },
    /// `exclusiveMaximum`.
    ExclusiveMaximum {
        /// The contract's decimal literal.
        literal: String,
    },
    /// `multipleOf`, on an integer only (ADR 0003 refuses one on a number).
    MultipleOf {
        /// The contract's decimal step.
        literal: String,
        /// The decimal step reduced to the exact integer step, which every validator checks with
        /// an integer remainder, never a floating-point division.
        integer_step: String,
        /// The issue message.
        message: String,
    },
}

impl ScalarCheck {
    /// The contract rule name of the check, as a validator's issue names it.
    #[must_use]
    pub const fn rule(&self) -> &'static str {
        match self {
            Self::Format { .. } => "format",
            Self::MinLength { .. } => "minLength",
            Self::MaxLength { .. } => "maxLength",
            Self::Pattern { .. } => "pattern",
            Self::Minimum { .. } => "minimum",
            Self::Maximum { .. } => "maximum",
            Self::ExclusiveMinimum { .. } => "exclusiveMinimum",
            Self::ExclusiveMaximum { .. } => "exclusiveMaximum",
            Self::MultipleOf { .. } => "multipleOf",
        }
    }
}

/// One member of an object, parameter set or proof list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldPlan {
    /// The key as written on the wire.
    pub key: String,
    /// The plan of its value.
    pub r#type: TypePlan,
    /// Whether it may be absent.
    pub optional: bool,
}

/// What an object validator does with a key it does not declare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnknownKeys {
    /// Report it as an issue.
    Refuse,
    /// Drop it.
    Strip,
}

impl UnknownKeys {
    /// The policy as the plan names it in a message: `refuse` or `strip`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Refuse => "refuse",
            Self::Strip => "strip",
        }
    }
}

/// The validator of an object: its unknown-key policy and its members in declaration order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectPlan {
    /// The unknown-key policy.
    pub unknown_keys: UnknownKeys,
    /// The members.
    pub fields: Vec<FieldPlan>,
}

/// What a plan walk needs: the IR, the planned names, where refusals go, and the direction its
/// schema references resolve in.
pub(super) struct PlanContext<'run> {
    pub(super) ir: &'run ContractIr,
    pub(super) layout: &'run ValidatorsLayout,
    pub(super) refusals: &'run mut Vec<Refusal>,
    pub(super) direction: SchemaDirection,
    /// The forms the target writes although the slice of the shared plan does not use them.
    pub(super) written_forms: WrittenForms,
}

/// The forms a target writes although most validators targets refuse them.
pub(super) type WrittenForms = &'static [NotGeneratedForm];

impl PlanContext<'_> {
    /// Refuses `form`, unless the target writes it.
    pub(super) fn refuse_unless_written(
        &mut self,
        form: NotGeneratedForm,
        description: &str,
        location: &IrLocation,
    ) {
        if !self.written_forms.contains(&form) {
            self.refusals
                .push(refuse_not_generated_yet(form, description, location));
        }
    }

    /// The plan of a value that may be `null`: `plan` itself where the target does not write it.
    pub(super) fn nullable_plan(&self, plan: TypePlan) -> TypePlan {
        if self.written_forms.contains(&NotGeneratedForm::TypeNullable) {
            return TypePlan::Nullable(Box::new(plan));
        }

        plan
    }
}

/// The plan of a property, item, body or parameter. No value is coerced: query and header
/// values arrive decoded.
pub(super) fn plan_type_use(
    type_use: &TypeUse,
    location: &IrLocation,
    context: &mut PlanContext<'_>,
) -> Result<TypePlan, TargetFailure> {
    let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
        context.refusals.push(refuse_unknown_value_at(
            &location.below(&["kind"]),
            type_use.tag(),
        ));

        return Ok(TypePlan::Refused);
    };

    if !holds_null_beside_its_type(&known) {
        return plain_type_plan(&known, location, context);
    }

    context.refuse_unless_written(
        NotGeneratedForm::TypeNullable,
        "A nullable type",
        &location.below(&["nullable"]),
    );

    let plain = plain_type_plan(&known, location, context)?;

    Ok(context.nullable_plan(plain))
}

/// Whether the type use is `nullable: true`. An opaque value holds `null` already.
pub(super) fn holds_null_beside_its_type(type_use: &KnownTypeUseRef<'_>) -> bool {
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

fn plain_type_plan(
    type_use: &KnownTypeUseRef<'_>,
    location: &IrLocation,
    context: &mut PlanContext<'_>,
) -> Result<TypePlan, TargetFailure> {
    match type_use {
        KnownTypeUseRef::Ref(ref_type) => ref_plan(ref_type, location, context),
        KnownTypeUseRef::Opaque(opaque_type) => Ok(TypePlan::Unknown {
            nullable: opaque_type.nullable == Some(true),
        }),
        KnownTypeUseRef::File(_) => {
            context.refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::TypeFile,
                "A file type",
                location,
            ));

            Ok(TypePlan::Refused)
        }
        KnownTypeUseRef::Enum(enum_type) => Ok(enum_plan(enum_type, location, context)),
        KnownTypeUseRef::Scalar(scalar_type) => scalar_plan(scalar_type, location, context),
        KnownTypeUseRef::Array(array_type) => {
            let items = plan_type_use(&array_type.items, &location.below(&["items"]), context)?;

            Ok(TypePlan::Array {
                items: Box::new(items),
                min_items: array_type.min_items,
                max_items: array_type.max_items,
            })
        }
    }
}

/// The schemas a plan refers to, in the order it meets them.
pub(super) fn referenced_schemas(plan: &TypePlan) -> Vec<&SchemaId> {
    match plan {
        TypePlan::Schema { schema_id, .. } => vec![schema_id],
        TypePlan::Array { items, .. } => referenced_schemas(items),
        TypePlan::Nullable(plan) => referenced_schemas(plan),
        _ => Vec::new(),
    }
}

fn schema_reference_plan(
    schema_id: &SchemaId,
    location: &IrLocation,
    context: &mut PlanContext<'_>,
) -> Result<TypePlan, TargetFailure> {
    if !context.ir.schemas.contains_key(schema_id) {
        context
            .refusals
            .push(refuse_undeclared_schema(schema_id.as_str(), location));

        return Ok(TypePlan::Refused);
    }

    let directions = require_name(&context.layout.schema_directions, schema_id)?;

    if !directions.contains(&context.direction) {
        context.refusals.push(refuse_inconsistent_ir(
            refusal_code::SCHEMA_DIRECTION_MISSING,
            &format!(
                "The schema '{schema_id}' is used in the {} direction, which its `directions` do not list",
                context.direction.as_str()
            ),
            location,
        ));

        return Ok(TypePlan::Refused);
    }

    Ok(TypePlan::Schema {
        schema_id: schema_id.clone(),
        export_name: require_name(&context.layout.schema_export_names, schema_id)?.clone(),
    })
}

fn ref_plan(
    type_use: &RefTypeUse,
    location: &IrLocation,
    context: &mut PlanContext<'_>,
) -> Result<TypePlan, TargetFailure> {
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

    schema_reference_plan(&type_use.schema, &location.below(&["schema"]), context)
}

fn enum_plan(
    type_use: &EnumTypeUse,
    location: &IrLocation,
    context: &mut PlanContext<'_>,
) -> TypePlan {
    if type_use.narrowed_to.is_some() {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::EnumNarrowedTo,
            "A narrowed enum",
            &location.below(&["narrowedTo"]),
        ));
    }

    let Some(declaration) = context.ir.enums.get(&type_use.r#enum) else {
        context.refusals.push(refuse_undeclared_enum(
            type_use.r#enum.as_str(),
            &location.below(&["enum"]),
        ));

        return TypePlan::Refused;
    };

    TypePlan::Enum {
        values: declaration.values.clone(),
        open_members: context.direction == SchemaDirection::Output,
    }
}
