//! The `schemas` module: an enum per contract enum, a struct per object schema and an enum per
//! tagged union, each with the serde attributes that give it the contract's names on the wire.

use seampact_code_model::is_nullable;
use seampact_ir::{
    ContractIr, Enum, KnownSchemaRef, ObjectSchema, Property, SchemaId, TypeUse, UnionSchema,
    UnionTag,
};
use seampact_plan::server_forms::{Delivery, REDACTED, Refusals, is_sensitive};
use seampact_target::IrLocation;

use crate::doc_comment::doc_comment;
use crate::rust_names::RustNames;
use crate::rust_types::RustTypes;
use crate::rust_writer::{RustWriter, string_literal};

const ENUM_DERIVES: &str =
    "#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ::serde::Serialize, ::serde::Deserialize)]";
const TYPE_DERIVES: &str =
    "#[derive(Clone, Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize)]";
/// The derives of a struct whose `Debug` is written, since it holds a sensitive value.
const REDACTED_TYPE_DERIVES: &str =
    "#[derive(Clone, PartialEq, ::serde::Serialize, ::serde::Deserialize)]";

/// The text of the `schemas` module of `ir`: its enums, then its schemas, each kind in the order of its ids.
///
/// A form this library does not write is refused through `refusals`.
pub fn schemas_module(ir: &ContractIr, names: &RustNames, refusals: &mut Refusals) -> String {
    let mut module = SchemasModule {
        names,
        types: RustTypes::new(ir, names),
        refusals,
        writer: RustWriter::new(),
    };
    let mut enums: Vec<(&str, &Enum)> = ir
        .enums
        .iter()
        .map(|(id, enumeration)| (id.as_str(), enumeration))
        .collect();
    let mut schemas: Vec<_> = ir.schemas.iter().collect();

    enums.sort_unstable_by_key(|(id, _)| *id);
    schemas.sort_unstable_by_key(|(id, _)| id.as_str());

    for (enum_id, enumeration) in enums {
        module.enumeration(enum_id, enumeration);
    }

    for (schema_id, schema) in schemas {
        let at = IrLocation::schema_location(schema_id.as_str());

        match KnownSchemaRef::try_from(schema) {
            Ok(KnownSchemaRef::Object(object)) => module.object(schema_id, object, &at),
            Ok(KnownSchemaRef::Union(union)) => module.union(schema_id, union, &at),
            Ok(KnownSchemaRef::Map(_)) => {
                module
                    .refusals
                    .waiting("schema.map", "A map", &at, Delivery::Consumer);
            }
            Err(_) => module
                .refusals
                .unknown_value(&at.below(&["kind"]), schema.tag()),
        }
    }

    module.writer.finish()
}

struct SchemasModule<'run> {
    names: &'run RustNames,
    types: RustTypes<'run>,
    refusals: &'run mut Refusals,
    writer: RustWriter,
}

/// A field of a generated struct.
struct StructField<'run> {
    doc: Vec<String>,
    name: &'run str,
    type_text: String,
    attributes: Vec<String>,
    is_sensitive: bool,
}

// A name `RustNames` lacks was refused there, so its item is left out here.
impl SchemasModule<'_> {
    fn enumeration(&mut self, enum_id: &str, enumeration: &Enum) {
        let Some(type_name) = self.names.enum_types.get(enum_id) else {
            return;
        };
        let variants = self.names.enum_variants.get(enum_id);

        self.writer.blank_line();
        self.writer.lines(&doc_comment(&enumeration.docs));
        self.writer.line(ENUM_DERIVES);
        self.writer.block(&format!("pub enum {type_name}"), |body| {
            for value in &enumeration.values {
                if let Some(variant) = variants.and_then(|variants| variants.get(value)) {
                    body.attribute("serde", &rename(value, variant));
                    body.line(&format!("{variant},"));
                }
            }
        });
    }

    fn union(&mut self, schema_id: &SchemaId, union: &UnionSchema, at: &IrLocation) {
        let property = match &union.tag {
            UnionTag::Body(tag) => &tag.property,
            UnionTag::Header(_) => {
                self.refusals.waiting(
                    "schema.union.header",
                    "A union told by a header",
                    &at.below(&["tag"]),
                    Delivery::Consumer,
                );

                return;
            }
            UnionTag::Unknown(unknown) => {
                self.refusals
                    .unknown_value(&at.below(&["tag", "in"]), unknown.tag());

                return;
            }
        };
        let id = schema_id.as_str();
        let (Some(type_name), Some(variants)) = (
            self.names.schema_types.get(id),
            self.names.union_variants.get(id),
        ) else {
            return;
        };

        self.writer.blank_line();
        self.writer.lines(&doc_comment(&union.docs));
        self.writer.line(TYPE_DERIVES);
        self.writer
            .attribute("serde", &[format!("tag = {}", string_literal(property))]);
        self.writer.block(&format!("pub enum {type_name}"), |body| {
            for variant in &union.variants {
                let value_type = self.names.schema_types.get(variant.schema.as_str());

                if let (Some(name), Some(value_type)) = (variants.get(&variant.tag), value_type) {
                    body.lines(&variant.docs.as_ref().map(doc_comment).unwrap_or_default());
                    body.attribute("serde", &rename(&variant.tag, name));
                    body.line(&format!("{name}({value_type}),"));
                }
            }
        });
    }

    fn object(&mut self, schema_id: &SchemaId, object: &ObjectSchema, at: &IrLocation) {
        let fields: Vec<StructField<'_>> = object
            .properties
            .iter()
            .enumerate()
            .filter_map(|(index, property)| {
                self.struct_field(schema_id, property, &at.below_index("properties", index))
            })
            .collect();
        let Some(type_name) = self.names.schema_types.get(schema_id.as_str()) else {
            return;
        };
        let is_redacted = fields.iter().any(|field| field.is_sensitive);

        self.writer.blank_line();
        self.writer.lines(&doc_comment(&object.docs));
        self.writer.line(if is_redacted {
            REDACTED_TYPE_DERIVES
        } else {
            TYPE_DERIVES
        });
        self.writer
            .block(&format!("pub struct {type_name}"), |body| {
                for field in &fields {
                    body.lines(&field.doc);
                    body.attribute("serde", &field.attributes);
                    body.field(field.name, &field.type_text);
                }
            });

        if is_redacted {
            redacted_debug(&mut self.writer, type_name, &fields);
        }
    }
}

impl<'run> SchemasModule<'run> {
    fn struct_field(
        &mut self,
        schema_id: &SchemaId,
        property: &Property,
        at: &IrLocation,
    ) -> Option<StructField<'run>> {
        if property.default.is_some() {
            self.refusals.waiting(
                "member.default",
                "A member with a default",
                &at.below(&["default"]),
                Delivery::Consumer,
            );
        }

        let value_type =
            self.types
                .member_type(schema_id, property, &at.below(&["type"]), self.refusals);
        let name = self
            .names
            .fields
            .get(schema_id.as_str())?
            .get(&property.name)?;
        let mut attributes = rename(&property.name, name);
        let is_nullable = property.nullable || is_nullable(&property.r#type);
        let is_opaque = matches!(property.r#type, TypeUse::Opaque(_));

        let type_text = match (property.optional, is_nullable) {
            (true, true) => {
                attributes.push("default".to_owned());
                attributes.push(skip_when("::seampact_runtime::Field::is_absent"));

                format!("::seampact_runtime::Field<{value_type}>")
            }
            (true, false) => {
                attributes.push(skip_when("Option::is_none"));

                format!("Option<{value_type}>")
            }
            // An opaque value holds `null` itself.
            (false, true) if !is_opaque => format!("Option<{value_type}>"),
            (false, _) => value_type,
        };

        Some(StructField {
            doc: doc_comment(&property.docs),
            name,
            type_text,
            attributes,
            is_sensitive: property.sensitive || is_sensitive(&property.r#type),
        })
    }
}

/// The serde argument that gives `written` its name on the wire; none when it is the same.
fn rename(wire_name: &str, written: &str) -> Vec<String> {
    if wire_name == written {
        return Vec::new();
    }

    vec![format!("rename = {}", string_literal(wire_name))]
}

fn skip_when(predicate: &str) -> String {
    format!("skip_serializing_if = {}", string_literal(predicate))
}

/// The `Debug` of a struct that prints its sensitive fields as `[redacted]`.
fn redacted_debug(writer: &mut RustWriter, type_name: &str, fields: &[StructField<'_>]) {
    let signature =
        "fn fmt(&self, formatter: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result";

    writer.blank_line();
    writer.block(&format!("impl ::std::fmt::Debug for {type_name}"), |body| {
        body.block(signature, |method| {
            method.line("formatter");
            method.indented(|chain| {
                chain.call(".debug_struct(", &[string_literal(type_name)], ")");

                for field in fields {
                    let value = if field.is_sensitive {
                        format!("&format_args!({})", string_literal(REDACTED))
                    } else {
                        format!("&self.{}", field.name)
                    };

                    chain.call(".field(", &[string_literal(field.name), value], ")");
                }

                chain.line(".finish()");
            });
        });
    });
}
