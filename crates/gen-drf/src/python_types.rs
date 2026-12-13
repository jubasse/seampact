//! The Python annotation of a contract type use in the dataclass types of the DRF target: `str`,
//! `int`, `float` and `bool` for scalars, `datetime`, `date`, `UUID` and `Decimal` for the
//! formats the type layer converts, the generated `StrEnum` and dataclass of an enum or an object
//! schema, `list` for an array and `object` for an opaque value, with `| None` when the use is
//! nullable. An annotation naming an object schema written further down the schemas module is
//! quoted whole, since a class body evaluates its annotations. A form the target does not serve
//! is refused by name.

use std::collections::HashSet;

use seampact_code_model::{StringEscapes, string_literal};
use seampact_family_python::ApiNames;
use seampact_ir::{
    ArrayTypeUse, ContractIr, EnumTypeUse, KnownSchemaRef, KnownTypeUseRef, RefTypeUse, ScalarType,
    ScalarTypeUse, TypeUse as IrTypeUse,
};
use seampact_plan::server_forms::Delivery;
use seampact_target::IrLocation;

use crate::module_parts::ModuleParts;

const NULLABLE: &str = " | None";
const OBJECT_TYPE: &str = "object";

/// A string `format` the type layer converts: the module and alias to import and the type.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FormatType {
    pub(crate) format: &'static str,
    pub(crate) module: &'static str,
    pub(crate) alias: &'static str,
    pub(crate) type_name: &'static str,
}

pub(crate) const FORMAT_TYPES: [FormatType; 4] = [
    FormatType {
        format: "date-time",
        module: "datetime",
        alias: "_datetime",
        type_name: "datetime",
    },
    FormatType {
        format: "date",
        module: "datetime",
        alias: "_datetime",
        type_name: "date",
    },
    FormatType {
        format: "uuid",
        module: "uuid",
        alias: "_uuid",
        type_name: "UUID",
    },
    FormatType {
        format: "decimal",
        module: "decimal",
        alias: "_decimal",
        type_name: "Decimal",
    },
];

/// The conversion of `format`, when the type layer has one.
pub(crate) fn format_type(format: &str) -> Option<&'static FormatType> {
    FORMAT_TYPES.iter().find(|known| known.format == format)
}

/// An annotation, and whether it names a class written further down the module.
struct Written {
    text: String,
    names_later_class: bool,
}

impl Written {
    fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            names_later_class: false,
        }
    }
}

/// Writes annotations. `schemas` is the prefix of a generated schema type (`_schemas.` outside
/// the schemas module); `defined`, when tracked, holds the object schemas already written above,
/// so a later one is named as a string.
pub(crate) struct PythonTypes<'run> {
    ir: &'run ContractIr,
    names: &'run ApiNames,
    schemas: &'static str,
    defined: Option<HashSet<String>>,
}

impl<'run> PythonTypes<'run> {
    pub(crate) fn new(ir: &'run ContractIr, names: &'run ApiNames, schemas: &'static str) -> Self {
        Self {
            ir,
            names,
            schemas,
            defined: None,
        }
    }

    /// The same types, quoting a schema class until [`PythonTypes::mark_defined`] names it.
    pub(crate) fn tracking_defined(mut self) -> Self {
        self.defined = Some(HashSet::new());

        self
    }

    pub(crate) fn mark_defined(&mut self, schema_id: &str) {
        if let Some(defined) = &mut self.defined {
            defined.insert(schema_id.to_owned());
        }
    }

    /// The annotation, with `| None` when the use itself is nullable, then `suffix`; quoted whole
    /// when it names a class written further down.
    pub(crate) fn annotation(
        &self,
        parts: &mut ModuleParts<'_>,
        type_use: &IrTypeUse,
        suffix: &str,
        at: &IrLocation,
    ) -> String {
        let written = self.nullable(parts, type_use, at);
        let annotation = format!("{}{suffix}", written.text);

        if written.names_later_class {
            return string_literal(&annotation, StringEscapes::Python);
        }

        annotation
    }

    fn nullable(
        &self,
        parts: &mut ModuleParts<'_>,
        type_use: &IrTypeUse,
        at: &IrLocation,
    ) -> Written {
        let mut written = self.base(parts, type_use, at);

        if use_nullable(type_use) {
            written.text.push_str(NULLABLE);
        }

        written
    }

    fn base(&self, parts: &mut ModuleParts<'_>, type_use: &IrTypeUse, at: &IrLocation) -> Written {
        let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
            return Self::unwritten_kind(parts, type_use.tag(), at);
        };

        match known {
            KnownTypeUseRef::Scalar(scalar) => Written::plain(Self::scalar(parts, scalar, at)),
            KnownTypeUseRef::Enum(enumeration) => self.enumeration(parts, enumeration, at),
            KnownTypeUseRef::Ref(reference) => self.object(parts, reference, at),
            KnownTypeUseRef::Array(array) => self.array(parts, array, at),
            KnownTypeUseRef::Opaque(_) => Written::plain(OBJECT_TYPE),
            KnownTypeUseRef::File(_) => Self::unwritten_kind(parts, type_use.tag(), at),
        }
    }

    fn unwritten_kind(parts: &mut ModuleParts<'_>, kind: &str, at: &IrLocation) -> Written {
        parts.refusals.waiting(
            &format!("type.{kind}"),
            &format!("A type use of kind '{kind}'"),
            at,
            Delivery::Consumer,
        );

        Written::plain(OBJECT_TYPE)
    }

    fn array(&self, parts: &mut ModuleParts<'_>, array: &ArrayTypeUse, at: &IrLocation) -> Written {
        let items = self.nullable(parts, &array.items, &at.below(&["items"]));

        Written {
            text: format!("list[{}]", items.text),
            names_later_class: items.names_later_class,
        }
    }

    fn scalar(parts: &mut ModuleParts<'_>, scalar: &ScalarTypeUse, at: &IrLocation) -> String {
        if let ScalarType::Unknown(unknown) = &scalar.r#type {
            parts
                .refusals
                .unknown_value(&at.below(&["type"]), unknown.as_str());

            return OBJECT_TYPE.to_owned();
        }

        let Some(format) = &scalar.format else {
            return plain_scalar(&scalar.r#type).to_owned();
        };
        let Some(converted) = format_type(format) else {
            parts.refusals.waiting(
                &format!("format.{format}"),
                &format!("The format '{format}'"),
                at,
                Delivery::Consumer,
            );

            return "str".to_owned();
        };
        let module = parts.imported(converted.module, converted.alias);

        format!("{module}.{}", converted.type_name)
    }

    fn enumeration(
        &self,
        parts: &mut ModuleParts<'_>,
        enumeration: &EnumTypeUse,
        at: &IrLocation,
    ) -> Written {
        if enumeration.narrowed_to.is_some() {
            parts.refusals.waiting(
                "enum.narrowed",
                "An enum narrowed at its use",
                at,
                Delivery::Consumer,
            );
        }

        let enum_id = enumeration.r#enum.as_str();

        let Some(name) = self.names.enum_classes.get(enum_id) else {
            parts
                .refusals
                .inconsistent("enum.missing", &format!("No enum '{enum_id}'"), at);

            return Written::plain("str");
        };

        Written::plain(format!("{}{name}", self.schemas))
    }

    fn object(
        &self,
        parts: &mut ModuleParts<'_>,
        reference: &RefTypeUse,
        at: &IrLocation,
    ) -> Written {
        let schema_id = reference.schema.as_str();
        let is_object = self.ir.schemas.get(schema_id).is_some_and(|schema| {
            matches!(
                KnownSchemaRef::try_from(schema),
                Ok(KnownSchemaRef::Object(_))
            )
        });
        let name = self
            .names
            .schema_classes
            .get(schema_id)
            .filter(|_| is_object);

        let Some(name) = name else {
            parts.refusals.inconsistent(
                "schema.ref.missing",
                &format!("No object schema '{schema_id}'"),
                at,
            );

            return Written::plain(OBJECT_TYPE);
        };
        let later = self
            .defined
            .as_ref()
            .is_some_and(|defined| !defined.contains(schema_id));

        Written {
            text: format!("{}{name}", self.schemas),
            names_later_class: later,
        }
    }
}

fn plain_scalar(scalar: &ScalarType) -> &'static str {
    match scalar {
        ScalarType::Integer => "int",
        ScalarType::Number => "float",
        ScalarType::Boolean => "bool",
        ScalarType::String | ScalarType::Unknown(_) => "str",
    }
}

/// Whether the use itself allows null.
///
/// Unlike the code model's `is_nullable`, which reads an opaque use as never nullable because the
/// PHP and Java types of an opaque value admit null on their own, an opaque use counts here when it
/// writes `nullable`: the Python annotation of an opaque value is `object`, which is written
/// `object | None` for a use that asks for it.
pub(crate) fn use_nullable(type_use: &IrTypeUse) -> bool {
    let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
        return false;
    };
    let nullable = match known {
        KnownTypeUseRef::Scalar(scalar) => scalar.nullable,
        KnownTypeUseRef::Enum(enumeration) => enumeration.nullable,
        KnownTypeUseRef::Ref(reference) => reference.nullable,
        KnownTypeUseRef::Array(array) => array.nullable,
        KnownTypeUseRef::Opaque(opaque) => opaque.nullable,
        KnownTypeUseRef::File(_) => None,
    };

    nullable == Some(true)
}
