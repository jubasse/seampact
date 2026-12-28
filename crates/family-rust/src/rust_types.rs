//! The Rust type of each use of a contract's types.

use std::collections::HashSet;

use seampact_code_model::is_nullable;
use seampact_ir::{
    ContractIr, KnownSchemaRef, KnownTypeUseRef, Property, ScalarType, ScalarTypeUse, SchemaId,
    TypeUse,
};
use seampact_plan::refusal_code::{ENUM_UNDECLARED, SCHEMA_UNDECLARED};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::IrLocation;

use crate::rust_names::RustNames;

/// The module of the schemas, as the other generated files name it.
const SCHEMAS_PATH: &str = "schemas::";
pub(crate) const TEXT: &str = "String";
const OPAQUE: &str = "::serde_json::Value";
/// The number formats a contract sends as text, which `i64` and `String` alone would write wrong or leave unchecked.
const WIDE_FORMATS: [&str; 2] = ["int64", "decimal"];

/// The types of an api, as the generated files name them.
#[derive(Debug, Clone, Copy)]
pub struct RustTypes<'run> {
    ir: &'run ContractIr,
    names: &'run RustNames,
    /// What stands before the name of a schema or an enum.
    schemas_path: &'static str,
}

impl<'run> RustTypes<'run> {
    /// The types of `ir`, under `names`, as the `schemas` module names them.
    #[must_use]
    pub const fn new(ir: &'run ContractIr, names: &'run RustNames) -> Self {
        Self {
            ir,
            names,
            schemas_path: "",
        }
    }

    /// The types of `ir`, under `names`, as a module beside `schemas` names them.
    pub(crate) const fn beside_schemas(ir: &'run ContractIr, names: &'run RustNames) -> Self {
        Self {
            ir,
            names,
            schemas_path: SCHEMAS_PATH,
        }
    }

    /// The type of `type_use`, an `Option` when it may be `null`.
    ///
    /// A form this library does not write is refused at `at`, and typed as text.
    pub fn type_text(self, type_use: &TypeUse, at: &IrLocation, refusals: &mut Refusals) -> String {
        let plain = self.plain_type(type_use, at, refusals);

        if is_nullable(type_use) {
            return format!("Option<{plain}>");
        }

        plain
    }

    /// The type of a member's value in the object `owner`, whatever its presence.
    ///
    /// A member whose own value leads back to `owner` is boxed, or the type would have no size.
    pub(crate) fn member_type(
        self,
        owner: &SchemaId,
        property: &Property,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> String {
        let plain = self.plain_type(&property.r#type, at, refusals);

        if self.is_boxed(owner, property) {
            return format!("Box<{plain}>");
        }

        plain
    }

    /// Whether the member's own value leads back to `owner`, the object that has it.
    pub(crate) fn is_boxed(self, owner: &SchemaId, property: &Property) -> bool {
        matches!(&property.r#type, TypeUse::Ref(reference) if self.holds(&reference.schema, owner))
    }

    /// The type of `type_use` when it is not `null`.
    pub(crate) fn plain_type(
        self,
        type_use: &TypeUse,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> String {
        let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
            refusals.unknown_value(&at.below(&["kind"]), type_use.tag());

            return TEXT.to_owned();
        };

        match known {
            KnownTypeUseRef::Scalar(scalar) => scalar_type(scalar, at, refusals).to_owned(),
            KnownTypeUseRef::Enum(enumeration) => {
                let id = enumeration.r#enum.as_str();

                if !self.ir.enums.contains_key(id) {
                    refusals.inconsistent(
                        ENUM_UNDECLARED,
                        &format!("The enum '{id}' is not declared"),
                        at,
                    );
                }

                self.named(self.names.enum_types.get(id))
            }
            KnownTypeUseRef::Ref(reference) => {
                self.schema_type(reference.schema.as_str(), at, refusals)
            }
            KnownTypeUseRef::Array(array) => {
                let items = self.type_text(&array.items, &at.below(&["items"]), refusals);

                format!("Vec<{items}>")
            }
            KnownTypeUseRef::Opaque(_) => OPAQUE.to_owned(),
            KnownTypeUseRef::File(_) => {
                refusals.waiting("type.file", "A file value", at, Delivery::Consumer);

                TEXT.to_owned()
            }
        }
    }

    /// The type of the schema `id`.
    pub(crate) fn schema_type(self, id: &str, at: &IrLocation, refusals: &mut Refusals) -> String {
        if !self.ir.schemas.contains_key(id) {
            refusals.inconsistent(
                SCHEMA_UNDECLARED,
                &format!("The schema '{id}' is not declared"),
                at,
            );
        }

        self.named(self.names.schema_types.get(id))
    }

    /// The name of a type, or text for one whose name was refused.
    fn named(self, type_name: Option<&String>) -> String {
        type_name.map_or_else(
            || TEXT.to_owned(),
            |name| format!("{}{name}", self.schemas_path),
        )
    }

    /// Whether a value of `from` holds a value of `owner` without a list between them.
    fn holds(self, from: &SchemaId, owner: &SchemaId) -> bool {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut pending = vec![from.as_str()];

        while let Some(schema_id) = pending.pop() {
            if schema_id == owner.as_str() {
                return true;
            }

            if seen.insert(schema_id) {
                pending.extend(self.held_schemas(schema_id));
            }
        }

        false
    }

    fn held_schemas(self, schema_id: &str) -> Vec<&'run str> {
        let schema = self.ir.schemas.get(schema_id).map(KnownSchemaRef::try_from);

        match schema {
            Some(Ok(KnownSchemaRef::Object(object))) => object
                .properties
                .iter()
                .filter_map(|property| match &property.r#type {
                    TypeUse::Ref(reference) => Some(reference.schema.as_str()),
                    _ => None,
                })
                .collect(),
            Some(Ok(KnownSchemaRef::Union(union))) => union
                .variants
                .iter()
                .map(|variant| variant.schema.as_str())
                .collect(),
            Some(Ok(KnownSchemaRef::Map(_)) | Err(_)) | None => Vec::new(),
        }
    }
}

fn scalar_type(scalar: &ScalarTypeUse, at: &IrLocation, refusals: &mut Refusals) -> &'static str {
    if let Some(format) = scalar.format.as_deref()
        && WIDE_FORMATS.contains(&format)
    {
        refusals.waiting(
            "format.wide",
            &format!("The format '{format}'"),
            &at.below(&["format"]),
            Delivery::AfterOneZero,
        );
    }

    if scalar.content.is_some() {
        refusals.waiting(
            "scalar.content",
            "A JSON string content",
            &at.below(&["content"]),
            Delivery::AfterOneZero,
        );
    }

    match &scalar.r#type {
        ScalarType::String => TEXT,
        ScalarType::Integer => "i64",
        ScalarType::Number => "f64",
        ScalarType::Boolean => "bool",
        ScalarType::Unknown(unknown) => {
            refusals.unknown_value(&at.below(&["type"]), unknown.as_str());

            TEXT
        }
    }
}
