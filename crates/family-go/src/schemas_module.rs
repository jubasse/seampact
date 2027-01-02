//! The file of the package `schemas`: a string type per contract enum, a struct per object schema and a sealed
//! interface per tagged union, with the `json` tags that give them the contract's names on the wire.

use seampact_ir::{
    ContractIr, Enum, KnownSchemaRef, ObjectSchema, Property, SchemaId, UnionSchema, UnionTag,
    UnionVariant,
};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::IrLocation;

use crate::aligned_rows::aligned_rows;
use crate::doc_comment::{declaration_comment, doc_comment};
use crate::go_file::{GoImports, go_file};
use crate::go_literal::{string_literal, struct_tag};
use crate::go_names::GoNames;
use crate::go_types::{GoTypes, JSON_TEXT_PACKAGE};
use crate::go_value::{indented_text, one_line_value};
use crate::go_writer::{GoConstant, GoField, GoWriter};
use crate::redaction::{MemberDisplay, PrintedMember, SensitiveSchemas, write_redacted_methods};
use crate::refusal_code::MEMBER_NAME_UNSUPPORTED;

pub(crate) const SCHEMAS_PACKAGE: &str = "schemas";
const PACKAGE_LINE: &str = "// Package schemas holds the types of the contract's schemas.";
const JSON_PACKAGE: &str = "encoding/json/v2";
const JSON_KEY: &str = "json";
/// The characters `encoding/json/v2` reads as the end or the quoting of a name in a `json` tag.
const NEVER_IN_A_JSON_NAME: [char; 5] = [',', '\\', '\'', '"', '`'];
/// The whole tag that hides a field from the JSON.
const HIDDEN_FIELD_NAME: &str = "-";
/// The field of a variant's wrapper that holds its schema.
pub(crate) const WRAPPED_FIELD: &str = "Value";
/// The key under which `slog` writes the members of a group beside the others, as the JSON of a variant does.
const INLINED_LOG_KEY: &str = "";
/// The file of the package `schemas` of `ir`: its enums, then its schemas, each kind in the order of its ids.
///
/// A form this library does not write is refused through `refusals`.
#[must_use]
pub fn schemas_module(ir: &ContractIr, names: &GoNames, refusals: &mut Refusals) -> String {
    let mut module = SchemasModule {
        names,
        types: GoTypes::new(ir, names),
        sensitive: SensitiveSchemas::of(ir),
        refusals,
        imports: GoImports::default(),
        writer: GoWriter::new(),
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

    go_file(
        SCHEMAS_PACKAGE,
        &[PACKAGE_LINE.to_owned()],
        &module.imports,
        module.writer,
    )
}

struct SchemasModule<'run> {
    names: &'run GoNames,
    types: GoTypes<'run>,
    sensitive: SensitiveSchemas<'run>,
    refusals: &'run mut Refusals,
    imports: GoImports,
    writer: GoWriter,
}

/// A variant of a union, as its wrapper is written.
struct Wrapper<'run> {
    name: &'run str,
    value_type: String,
    variant: &'run UnionVariant,
}

// A name `GoNames` lacks was refused there, so its item is left out here.
impl SchemasModule<'_> {
    fn enumeration(&mut self, enum_id: &str, enumeration: &Enum) {
        let (Some(type_name), Some(names)) = (
            self.names.enum_types.get(enum_id),
            self.names.enum_constants.get(enum_id),
        ) else {
            return;
        };
        let sentence = format!("{type_name} is the enum {enum_id} of the contract.");
        let constants: Vec<GoConstant> = enumeration
            .values
            .iter()
            .filter_map(|value| {
                Some(GoConstant {
                    comment: Vec::new(),
                    name: names.get(value)?.clone(),
                    type_text: type_name.clone(),
                    value: string_literal(value),
                })
            })
            .collect();

        self.writer.blank_line();
        self.writer
            .lines(&declaration_comment(&sentence, &enumeration.docs, None));
        self.writer.line(&format!("type {type_name} string"));
        self.writer.blank_line();
        self.writer.line(&format!("// The values of {type_name}."));
        self.writer.constants(&constants);
    }

    fn object(&mut self, schema_id: &SchemaId, object: &ObjectSchema, at: &IrLocation) {
        let (fields, printed): (Vec<GoField>, Vec<PrintedMember>) = object
            .properties
            .iter()
            .enumerate()
            .filter_map(|(index, property)| {
                self.field(schema_id, property, &at.below_index("properties", index))
            })
            .unzip();
        let Some(type_name) = self.names.schema_types.get(schema_id.as_str()) else {
            return;
        };

        self.writer.blank_line();
        self.writer.lines(&declaration_comment(
            &schema_sentence(type_name, schema_id),
            &object.docs,
            object.deprecated,
        ));
        self.writer.structure(type_name, &fields);

        if self.sensitive.contains(schema_id.as_str()) {
            write_redacted_methods(
                &mut self.writer,
                &mut self.imports,
                type_name,
                None,
                &printed,
            );
        }
    }

    fn field(
        &mut self,
        schema_id: &SchemaId,
        property: &Property,
        at: &IrLocation,
    ) -> Option<(GoField, PrintedMember)> {
        if property.default.is_some() {
            self.refusals.waiting(
                "member.default",
                "A member with a default",
                &at.below(&["default"]),
                Delivery::Consumer,
            );
        }

        refuse_unwritable_name(&property.name, &at.below(&["name"]), self.refusals);

        let member = self.types.member_type(
            schema_id,
            property,
            &at.below(&["type"]),
            &mut self.imports,
            self.refusals,
        );
        let name = self
            .names
            .fields
            .get(schema_id.as_str())?
            .get(&property.name)?;
        let printed = PrintedMember {
            field: name.clone(),
            log_key: property.name.clone(),
            display: self.sensitive.display_of(property, &member.type_text),
        };
        let field = GoField {
            comment: doc_comment(&property.docs, Some(property.deprecated)),
            name: Some(name.clone()),
            type_text: member.type_text,
            tag: Some(json_tag(&property.name, member.absent_option)),
        };

        Some((field, printed))
    }

    fn union(&mut self, schema_id: &SchemaId, union: &UnionSchema, at: &IrLocation) {
        let tag_name = match &union.tag {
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

        refuse_unwritable_name(tag_name, &at.below(&["tag", "property"]), self.refusals);

        let id = schema_id.as_str();
        let (Some(type_name), Some(names)) = (
            self.names.schema_types.get(id),
            self.names.union_variants.get(id),
        ) else {
            return;
        };
        let wrappers: Vec<Wrapper<'_>> = union
            .variants
            .iter()
            .enumerate()
            .filter_map(|(index, variant)| {
                let place = at.below_index("variants", index).below(&["schema"]);

                Some(Wrapper {
                    name: names.get(&variant.tag)?,
                    value_type: self.types.schema_type(
                        variant.schema.as_str(),
                        &place,
                        self.refusals,
                    ),
                    variant,
                })
            })
            .collect();
        // Unexported, so that no other package adds a variant. `is` keeps it from being a keyword.
        let marker = format!("is{type_name}()");
        let sentence = format!(
            "{} It is sealed: {}.",
            schema_sentence(type_name, schema_id),
            listed(&wrappers)
        );

        self.imports.standard(JSON_TEXT_PACKAGE);
        self.imports.standard(JSON_PACKAGE);
        self.writer.blank_line();
        self.writer.lines(&declaration_comment(
            &sentence,
            &union.docs,
            union.deprecated,
        ));
        self.writer
            .block(&format!("type {type_name} interface"), |body| {
                body.line(&marker);
            });

        for wrapper in &wrappers {
            write_wrapper(&mut self.writer, type_name, &marker, tag_name, wrapper);

            if self.sensitive.contains(wrapper.variant.schema.as_str()) {
                write_redacted_methods(
                    &mut self.writer,
                    &mut self.imports,
                    wrapper.name,
                    Some((tag_name, &wrapper.variant.tag)),
                    &[PrintedMember {
                        field: WRAPPED_FIELD.to_owned(),
                        log_key: INLINED_LOG_KEY.to_owned(),
                        display: MemberDisplay::Value,
                    }],
                );
            }
        }
    }
}

/// The tag of a field `name` on the wire, with the option that leaves it out when absent.
pub(crate) fn json_tag(name: &str, absent_option: Option<&str>) -> String {
    let options: Vec<&str> = [Some(name), absent_option].into_iter().flatten().collect();

    struct_tag(&[(JSON_KEY, &options.join(","))])
}

/// Refuses a wire name that no `json` tag can hold.
pub(crate) fn refuse_unwritable_name(name: &str, at: &IrLocation, refusals: &mut Refusals) {
    if !name.is_empty() && name != HIDDEN_FIELD_NAME && !name.contains(NEVER_IN_A_JSON_NAME) {
        return;
    }

    refusals.add(
        MEMBER_NAME_UNSUPPORTED,
        format!("Go cannot write the member name {name:?} in a `json` tag."),
        "Rename the member without comma, quote, backtick or backslash; `-` alone is no name either.",
        at,
    );
}

fn schema_sentence(type_name: &str, schema_id: &SchemaId) -> String {
    format!("{type_name} is the schema {schema_id} of the contract.")
}

/// The names of `wrappers`, as a sentence lists them.
fn listed(wrappers: &[Wrapper<'_>]) -> String {
    let names: Vec<&str> = wrappers.iter().map(|wrapper| wrapper.name).collect();

    match names.as_slice() {
        [others @ .., last] if !others.is_empty() => {
            format!("{} or {last}", others.join(", "))
        }
        _ => names.concat(),
    }
}

/// Writes the wrapper of a variant: the schema is also used where nothing tells its tag, so the wrapper alone writes it.
fn write_wrapper(
    writer: &mut GoWriter,
    union_type: &str,
    marker: &str,
    tag_name: &str,
    wrapper: &Wrapper<'_>,
) {
    let Wrapper {
        name,
        value_type,
        variant,
    } = wrapper;
    let sentence = format!(
        "{name} is the variant {} of {union_type}.",
        string_literal(&variant.tag)
    );
    let comment = variant.docs.as_ref().map_or_else(
        || vec![format!("// {sentence}")],
        |docs| declaration_comment(&sentence, docs, None),
    );
    let value_field = GoField {
        comment: Vec::new(),
        name: Some(WRAPPED_FIELD.to_owned()),
        type_text: value_type.clone(),
        tag: None,
    };

    writer.blank_line();
    writer.lines(&comment);
    writer.structure(name, &[value_field]);
    writer.blank_line();
    writer.block(&format!("func ({name}) {marker}"), |_| {});
    writer.blank_line();
    writer.line("// MarshalJSONTo writes the members of the value after the tag of the variant.");
    writer.block(
        &format!("func (v {name}) MarshalJSONTo(encoder *jsontext.Encoder) error"),
        |body| {
            let fields = aligned_rows(vec![
                vec![
                    "Tag".to_owned(),
                    "string".to_owned(),
                    struct_tag(&[(JSON_KEY, tag_name)]),
                ],
                vec![
                    "Value".to_owned(),
                    value_type.clone(),
                    struct_tag(&[(JSON_KEY, ",embed")]),
                ],
            ]);
            let written = one_line_value(
                "",
                &[
                    ("Tag".to_owned(), string_literal(&variant.tag)),
                    ("Value".to_owned(), "v.Value".to_owned()),
                ],
            );

            body.line(&format!(
                "return json.MarshalEncode(encoder, struct {{\n{}\n}}{written})",
                indented_text(&fields.join("\n"), 1)
            ));
        },
    );
}
