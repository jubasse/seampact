//! The Java types of the IR's type uses, with the Bean Validation constraints whose Jakarta
//! meaning is the contract's: `@Min`, `@Max`, `@DecimalMin`, `@DecimalMax`, `@Size` on arrays,
//! `@NotNull` and `@Valid`. String lengths, patterns, formats and `multipleOf` differ in meaning
//! and stay with the generated structural validator.

use seampact_ir::{
    ArrayTypeUse, KnownTypeUseRef, Refinements, ScalarType, ScalarTypeUse, TypeUse as IrTypeUse,
};
use seampact_target::TargetFailure;

use crate::languages::java::java_classes::{
    DECIMAL_MAX, DECIMAL_MIN, FIELD, MAX, MIN, NOT_NULL, OBJECT, OPTIONAL, SIZE, VALID,
};
use crate::tree::{Argument, Attribute, Expression, TypeUse};
use crate::type_mapping::{TypeMapping, TypeNames, is_nullable};

const DECIMAL_FORMAT: &str = "decimal";
const PRIMITIVES: [(&str, &str); 4] = [
    ("boolean", "Boolean"),
    ("long", "Long"),
    ("double", "Double"),
    ("int", "Integer"),
];

/// Java's type rows: portable string formats with a `java.time`, `java.util` or `java.math` type;
/// any other format stays a `String`. A decimal keeps its string wire shape.
pub const JAVA_TYPES: TypeMapping = TypeMapping {
    string: "String",
    integer: "long",
    number: "double",
    boolean: "boolean",
    formats: &[
        ("uuid", "java.util.UUID"),
        ("date-time", "java.time.OffsetDateTime"),
        ("date", "java.time.LocalDate"),
        (DECIMAL_FORMAT, "java.math.BigDecimal"),
    ],
    list: "java.util.List",
    map: "java.util.Map",
    opaque: "tools.jackson.databind.JsonNode",
};

/// How a member holds its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// Present and never null.
    Required,
    /// Present, possibly null: a plain reference.
    Nullable,
    /// Possibly absent, never null: `Optional<T>`.
    Optional,
    /// Absent, null or a value: `Field<T>`.
    ThreeState,
}

impl Presence {
    /// The presence of a member that is `optional` (may be absent) and `nullable`.
    #[must_use]
    pub const fn of(optional: bool, nullable: bool) -> Self {
        match (optional, nullable) {
            (true, true) => Self::ThreeState,
            (true, false) => Self::Optional,
            (false, true) => Self::Nullable,
            (false, false) => Self::Required,
        }
    }
}

/// Whether a primitive or its box is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Boxing {
    Primitive,
    Boxed,
}

/// The Java types of IR type uses; the classes it names are written through `names`.
pub struct JavaTypeMapper<'names> {
    names: &'names mut dyn TypeNames,
}

impl<'names> JavaTypeMapper<'names> {
    /// A mapper writing class names through `names`.
    pub fn new(names: &'names mut dyn TypeNames) -> Self {
        Self { names }
    }

    /// The type of a member with `presence`; a class `names` does not write is `Object`, and the
    /// class that is missing is reported where the layout names the kept forms.
    ///
    /// # Errors
    ///
    /// Never today: the signature keeps the shape of the other languages' mappings.
    pub fn member_type(
        &mut self,
        type_use: &IrTypeUse,
        presence: Presence,
    ) -> Result<TypeUse, TargetFailure> {
        match presence {
            Presence::Required => Ok(self.required(type_use)),
            Presence::Nullable => Ok(self.value_type(type_use, Boxing::Boxed)),
            Presence::Optional => Ok(self.generic(OPTIONAL, type_use)),
            Presence::ThreeState => Ok(self.generic(FIELD, type_use)),
        }
    }

    /// A required, validated reference to the generated record `class_name`.
    pub fn schema_reference(&mut self, class_name: &str) -> TypeUse {
        let annotations = vec![
            self.annotation(VALID, Vec::new()),
            self.annotation(NOT_NULL, Vec::new()),
        ];

        TypeUse::named(class_name).annotated(annotations)
    }

    /// The annotation of `class` with `arguments`, its class written through `names`.
    pub fn annotation(&mut self, class: &str, arguments: Vec<Argument>) -> Attribute {
        Attribute {
            name: self.names.mapped_type(class),
            arguments,
        }
    }

    fn generic(&mut self, wrapper: &str, type_use: &IrTypeUse) -> TypeUse {
        let value = self.value_type(type_use, Boxing::Boxed);

        TypeUse::Named {
            name: self.names.mapped_type(wrapper),
            arguments: vec![value],
        }
    }

    fn required(&mut self, type_use: &IrTypeUse) -> TypeUse {
        let value = self.value_type(type_use, Boxing::Primitive);

        if is_primitive(&value) {
            return value;
        }

        let not_null = self.annotation(NOT_NULL, Vec::new());

        value.annotated(vec![not_null])
    }

    fn value_type(&mut self, type_use: &IrTypeUse, boxing: Boxing) -> TypeUse {
        let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
            return TypeUse::named(OBJECT);
        };

        match known {
            KnownTypeUseRef::Ref(reference) => {
                let class = self
                    .names
                    .schema_type(&reference.schema)
                    .unwrap_or_else(|| OBJECT.to_owned());
                let valid = self.annotation(VALID, Vec::new());

                TypeUse::named(&class).annotated(vec![valid])
            }
            KnownTypeUseRef::Enum(enumeration) => {
                let class = self
                    .names
                    .enum_type(&enumeration.r#enum)
                    .unwrap_or_else(|| OBJECT.to_owned());

                TypeUse::named(&class)
            }
            KnownTypeUseRef::Array(array) => self.array_type(array),
            KnownTypeUseRef::Scalar(scalar) => self.scalar_type(scalar, boxing),
            // An opaque value is any JSON the contract does not shape: the handler reads it as a tree.
            KnownTypeUseRef::Opaque(_) => {
                TypeUse::named(&self.names.mapped_type(JAVA_TYPES.opaque))
            }
            KnownTypeUseRef::File(_) => TypeUse::named(OBJECT),
        }
    }

    fn array_type(&mut self, array: &ArrayTypeUse) -> TypeUse {
        let item_presence = if is_nullable(&array.items) {
            Presence::Nullable
        } else {
            Presence::Required
        };
        let item = match self.member_type(&array.items, item_presence) {
            Ok(item) => boxed(item),
            Err(_) => TypeUse::named(OBJECT),
        };
        let list = TypeUse::Named {
            name: self.names.mapped_type(JAVA_TYPES.list),
            arguments: vec![item],
        };
        let mut size = Vec::new();

        if let Some(minimum) = array.min_items {
            size.push(named("min", Expression::Number(minimum.to_string())));
        }

        if let Some(maximum) = array.max_items {
            size.push(named("max", Expression::Number(maximum.to_string())));
        }

        if size.is_empty() {
            return list;
        }

        let size = self.annotation(SIZE, size);

        list.annotated(vec![size])
    }

    fn scalar_type(&mut self, scalar: &ScalarTypeUse, boxing: Boxing) -> TypeUse {
        let boxed_or_not = |primitive: &str| match boxing {
            Boxing::Primitive => TypeUse::named(primitive),
            Boxing::Boxed => boxed(TypeUse::named(primitive)),
        };
        let base = match &scalar.r#type {
            ScalarType::String => {
                let mapped = scalar
                    .format
                    .as_deref()
                    .and_then(|format| format_class(format));

                match mapped {
                    Some(class) => TypeUse::named(&self.names.mapped_type(class)),
                    None => TypeUse::named(JAVA_TYPES.string),
                }
            }
            ScalarType::Boolean => boxed_or_not(JAVA_TYPES.boolean),
            ScalarType::Integer => boxed_or_not(JAVA_TYPES.integer),
            ScalarType::Number => boxed_or_not(JAVA_TYPES.number),
            ScalarType::Unknown(_) => TypeUse::named(OBJECT),
        };
        let bounds = self.bound_annotations(
            &scalar.refinements,
            matches!(scalar.r#type, ScalarType::Integer),
        );

        base.annotated(bounds)
    }

    fn bound_annotations(&mut self, refinements: &Refinements, integer: bool) -> Vec<Attribute> {
        let bounds = [
            (
                refinements.minimum.as_ref(),
                Inclusion::Inclusive,
                Side::Lower,
            ),
            (
                refinements.exclusive_minimum.as_ref(),
                Inclusion::Exclusive,
                Side::Lower,
            ),
            (
                refinements.maximum.as_ref(),
                Inclusion::Inclusive,
                Side::Upper,
            ),
            (
                refinements.exclusive_maximum.as_ref(),
                Inclusion::Exclusive,
                Side::Upper,
            ),
        ];

        bounds
            .into_iter()
            .filter_map(|(literal, inclusion, side)| {
                literal.map(|literal| self.bound(literal.as_str(), inclusion, side, integer))
            })
            .collect()
    }

    // `@Min` and `@Max` take a long, so an inclusive whole bound of an integer uses them; any
    // other bound is a `@DecimalMin` or `@DecimalMax` with its `inclusive` flag.
    fn bound(
        &mut self,
        literal: &str,
        inclusion: Inclusion,
        side: Side,
        integer: bool,
    ) -> Attribute {
        let whole = literal.parse::<i64>().ok();

        if let (true, Inclusion::Inclusive, Some(whole)) = (integer, inclusion, whole) {
            let class = if side == Side::Lower { MIN } else { MAX };

            return self.annotation(
                class,
                vec![Argument::positional(Expression::Number(whole_literal(
                    whole,
                )))],
            );
        }

        let class = if side == Side::Lower {
            DECIMAL_MIN
        } else {
            DECIMAL_MAX
        };
        let text = Expression::StringLiteral(literal.to_owned());

        if inclusion == Inclusion::Inclusive {
            return self.annotation(class, vec![Argument::positional(text)]);
        }

        self.annotation(
            class,
            vec![
                named("value", text),
                named("inclusive", Expression::Boolean(false)),
            ],
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Inclusion {
    Inclusive,
    Exclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Lower,
    Upper,
}

fn named(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}

fn format_class(format: &str) -> Option<&'static str> {
    JAVA_TYPES
        .formats
        .iter()
        .find(|(known, _)| *known == format)
        .map(|(_, class)| *class)
}

// A literal that fits an `int` is written as one, any other whole bound as a `long`.
fn whole_literal(value: i64) -> String {
    if i32::try_from(value).is_ok() {
        value.to_string()
    } else {
        format!("{value}L")
    }
}

fn is_primitive(type_use: &TypeUse) -> bool {
    match type_use {
        TypeUse::Named { name, arguments } => {
            arguments.is_empty() && PRIMITIVES.iter().any(|(primitive, _)| primitive == name)
        }
        TypeUse::Annotated { inner, .. } => is_primitive(inner),
        TypeUse::Nullable(_) | TypeUse::WithMetadata { .. } => false,
    }
}

/// `type_use` as a type argument: a primitive boxed, keeping its annotations.
#[must_use]
pub fn boxed(type_use: TypeUse) -> TypeUse {
    match type_use {
        TypeUse::Named { name, arguments } if arguments.is_empty() => {
            let boxed_name = PRIMITIVES
                .iter()
                .find(|(primitive, _)| *primitive == name)
                .map_or(name, |(_, boxed)| (*boxed).to_owned());

            TypeUse::named(&boxed_name)
        }
        TypeUse::Annotated { attributes, inner } => boxed(*inner).annotated(attributes),
        other => other,
    }
}

/// Whether a type use, or the items of an array of it, is a decimal: a `BigDecimal` written as a
/// JSON string.
#[must_use]
pub fn is_decimal(type_use: &IrTypeUse) -> bool {
    match KnownTypeUseRef::try_from(type_use) {
        Ok(KnownTypeUseRef::Scalar(scalar)) => {
            matches!(scalar.r#type, ScalarType::String)
                && scalar.format.as_deref() == Some(DECIMAL_FORMAT)
        }
        Ok(KnownTypeUseRef::Array(array)) => is_decimal(&array.items),
        _ => false,
    }
}
