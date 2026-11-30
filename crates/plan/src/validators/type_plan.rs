//! What every validator library checks for one type use, whatever its syntax.

use seampact_ir::SchemaId;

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
