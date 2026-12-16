//! A language's mapping of the IR's type uses to written types.

use seampact_diagnostics::InternalError;
use seampact_ir::{
    EnumId, KnownTypeUseRef, ScalarType, ScalarTypeUse, SchemaId, TypeUse as IrTypeUse,
};
use seampact_target::TargetFailure;

use crate::tree::TypeUse;

/// The written type of each IR type a language maps; its rows come with the language's brief
/// (`PhpTypes.php`, `python_types.py`, `JavaTypes.kt`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeMapping {
    /// The type of a `string` scalar.
    pub string: &'static str,
    /// The type of an `integer` scalar.
    pub integer: &'static str,
    /// The type of a `number` scalar.
    pub number: &'static str,
    /// The type of a `boolean` scalar.
    pub boolean: &'static str,
    /// The type of each string `format` the language maps, such as `date-time`.
    pub formats: &'static [(&'static str, &'static str)],
    /// The type of an array, its item type as the type argument.
    pub list: &'static str,
    /// The type of a map, its key and value types as the type arguments.
    pub map: &'static str,
    /// The type of an opaque value, which admits null without being nullable.
    pub opaque: &'static str,
}

/// The names a file writes for the types a mapping cannot name alone: the classes of the api's
/// schemas and enums, and a class the mapping itself names.
///
/// Each name is the one to write in the file, which an implementation claims for the rest of
/// that file (the short name of an imported class).
pub trait TypeNames {
    /// The class written for the object schema `schema`, `None` for one the target does not
    /// write.
    fn schema_type(&mut self, schema: &SchemaId) -> Option<String>;

    /// The class written for the enum `enumeration`, `None` for one the target does not write.
    fn enum_type(&mut self, enumeration: &EnumId) -> Option<String>;

    /// The name to write for `mapped`, a type a mapping names that may need an import, such as
    /// the type of a format; a builtin type is answered unchanged.
    fn mapped_type(&mut self, mapped: &str) -> String;

    /// The value type of the map schema `schema`, `None` for a schema that is no map the target
    /// writes inline as the language's map type.
    fn map_values(&self, _schema: &SchemaId) -> Option<IrTypeUse> {
        None
    }
}

/// The written type of `type_use` under `types`: the scalar of its JSON type or its format, an
/// array of its items, a class of `names`, an opaque value; nullable when the use is.
///
/// An opaque value admits null already, so it is never wrapped.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a use the target kept and no written type exists for: a file,
/// a class `names` does not write, a scalar type this revision does not know, a use of a kind
/// this revision does not know.
pub fn map_type_use(
    type_use: &IrTypeUse,
    types: &TypeMapping,
    names: &mut dyn TypeNames,
) -> Result<TypeUse, TargetFailure> {
    let plain = map_plain_type_use(type_use, types, names)?;

    if is_nullable(type_use) {
        return Ok(or_null(plain, types));
    }

    Ok(plain)
}

/// `type_use` admitting null, unchanged when it already does.
#[must_use]
pub(crate) fn or_null(type_use: TypeUse, types: &TypeMapping) -> TypeUse {
    match type_use {
        TypeUse::Nullable(_) => type_use,
        TypeUse::Named { ref name, .. } if name == types.opaque => type_use,
        plain @ (TypeUse::Named { .. }
        | TypeUse::Annotated { .. }
        | TypeUse::WithMetadata { .. }) => plain.nullable(),
    }
}

/// `type_use` without its null alternative.
#[must_use]
pub(crate) fn without_null(type_use: TypeUse) -> TypeUse {
    match type_use {
        TypeUse::Nullable(inner) => *inner,
        plain @ (TypeUse::Named { .. }
        | TypeUse::Annotated { .. }
        | TypeUse::WithMetadata { .. }) => plain,
    }
}

/// Whether the use itself admits null; an opaque value admits it without being nullable.
#[must_use]
pub fn is_nullable(type_use: &IrTypeUse) -> bool {
    let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
        return false;
    };

    let nullable = match known {
        KnownTypeUseRef::Scalar(scalar) => scalar.nullable,
        KnownTypeUseRef::Enum(enumeration) => enumeration.nullable,
        KnownTypeUseRef::Ref(reference) => reference.nullable,
        KnownTypeUseRef::Array(array) => array.nullable,
        KnownTypeUseRef::Opaque(_) | KnownTypeUseRef::File(_) => None,
    };

    nullable == Some(true)
}

fn map_plain_type_use(
    type_use: &IrTypeUse,
    types: &TypeMapping,
    names: &mut dyn TypeNames,
) -> Result<TypeUse, TargetFailure> {
    let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
        return Err(no_written_type(type_use.tag()));
    };

    match known {
        KnownTypeUseRef::Array(array) => {
            let items = map_type_use(&array.items, types, names)?;

            Ok(TypeUse::Named {
                name: types.list.to_owned(),
                arguments: vec![items],
            })
        }
        KnownTypeUseRef::Enum(enumeration) => names
            .enum_type(&enumeration.r#enum)
            .map(|name| TypeUse::named(&name))
            .ok_or_else(|| no_written_type(type_use.tag())),
        KnownTypeUseRef::Ref(reference) => {
            if let Some(values) = names.map_values(&reference.schema) {
                return Ok(TypeUse::Named {
                    name: types.map.to_owned(),
                    arguments: vec![
                        TypeUse::named(types.string),
                        map_type_use(&values, types, names)?,
                    ],
                });
            }

            names
                .schema_type(&reference.schema)
                .map(|name| TypeUse::named(&name))
                .ok_or_else(|| no_written_type(type_use.tag()))
        }
        KnownTypeUseRef::Opaque(_) => Ok(TypeUse::named(types.opaque)),
        KnownTypeUseRef::Scalar(scalar) => map_scalar(scalar, types, names),
        KnownTypeUseRef::File(_) => Err(no_written_type(type_use.tag())),
    }
}

fn map_scalar(
    scalar: &ScalarTypeUse,
    types: &TypeMapping,
    names: &mut dyn TypeNames,
) -> Result<TypeUse, TargetFailure> {
    let mapped_format = scalar.format.as_deref().and_then(|format| {
        types
            .formats
            .iter()
            .find(|(known, _)| *known == format)
            .map(|(_, mapped)| *mapped)
    });

    if let Some(mapped) = mapped_format {
        return Ok(TypeUse::named(&names.mapped_type(mapped)));
    }

    let written = match &scalar.r#type {
        ScalarType::String => types.string,
        ScalarType::Integer => types.integer,
        ScalarType::Number => types.number,
        ScalarType::Boolean => types.boolean,
        ScalarType::Unknown(unknown) => {
            return Err(InternalError::new(format!(
                "The scalar type '{}' was kept but has no written type.",
                unknown.as_str()
            ))
            .into());
        }
    };

    Ok(TypeUse::named(written))
}

fn no_written_type(tag: &str) -> TargetFailure {
    InternalError::new(format!(
        "The {tag} type use was kept but has no written type."
    ))
    .into()
}
