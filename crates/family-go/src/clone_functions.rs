//! The functions that copy a value of the package `schemas` in depth, so that a rule of the app cannot change the input
//! its handler receives.

use seampact_ir::{
    ContractIr, KnownSchemaRef, ObjectSchema, Param, Schema, SchemaId, TypeUse, UnionSchema,
};

use crate::go_file::GoImports;
use crate::go_names::GoNames;
use crate::go_types::{GoTypes, RUNTIME_PACKAGE, Shape};
use crate::go_writer::GoWriter;
use crate::operation_names::MemberNames;
use crate::reached_schemas::ReachedSchemas;
use crate::schemas_module::WRAPPED_FIELD;
use crate::value_walk::{Place, VALUE, ValueWalk, WalkedType, apart};

const VERB: &str = "clone";
const LISTS_PACKAGE: &str = "slices";

/// The unexported `clone<Type>` functions of a package beside `schemas`: those its copies call, and no other.
#[derive(Debug)]
pub struct CloneFunctions<'run> {
    walk: ValueWalk<'run>,
}

impl<'run> CloneFunctions<'run> {
    /// The functions of a package that imports `schemas` from `schemas_path`.
    #[must_use]
    pub fn new(ir: &'run ContractIr, names: &'run GoNames, schemas_path: &'run str) -> Self {
        let types = GoTypes::new(ir, names);
        let reached = ReachedSchemas::of(ir, |reached, schema| shares(types, reached, schema));

        Self {
            walk: ValueWalk::new(VERB, ir, names, schemas_path, reached),
        }
    }

    /// Writes the statements that replace the value of `type_use` at `place` with a copy; none when an assignment
    /// already copies it. A variant of a union is one a decoder built, never a pointer to it.
    pub fn copy(
        &mut self,
        place: &Place,
        type_use: &'run TypeUse,
        imports: &mut GoImports,
        writer: &mut GoWriter,
    ) {
        let shape = self.walk.types.item_shape(type_use);

        apart(writer, |statements| {
            self.copy_held(place, shape, type_use, imports, statements);
        });
    }

    /// Writes the statements that replace the member at `place` with a copy, as [`Self::copy`] does for a value.
    pub(crate) fn copy_member(
        &mut self,
        place: &Place,
        shape: Shape,
        type_use: &'run TypeUse,
        imports: &mut GoImports,
        writer: &mut GoWriter,
    ) {
        apart(writer, |statements| {
            self.copy_held(place, shape, type_use, imports, statements);
        });
    }

    /// Writes the statement that replaces the value of `schema` at `place`, or what the pointer there leads to, with a
    /// copy; none when an assignment already copies it.
    pub(crate) fn copy_schema(
        &mut self,
        place: &str,
        is_pointer: bool,
        schema: &'run SchemaId,
        writer: &mut GoWriter,
    ) {
        let held = if is_pointer {
            format!("*{place}")
        } else {
            place.to_owned()
        };
        let copy = if self.walk.reached.contains(schema.as_str()) {
            let clone = self.walk.function(WalkedType::Schema(schema.as_str()));

            format!("{clone}({held})")
        } else {
            held
        };

        if is_pointer {
            writer.block(&format!("if {place} != nil"), |body| {
                body.line(&format!("{place} = new({copy})"));
            });
        } else if copy != place {
            writer.line(&format!("{place} = {copy}"));
        }
    }

    /// Whether the struct `names` of the parameters `declared` has a method `clone`: an assignment does not copy it whole.
    pub(crate) fn has_part_clone(&self, names: &MemberNames, declared: &[Param]) -> bool {
        declared
            .iter()
            .filter(|param| names.fields.contains_key(&param.name))
            .any(|param| {
                let shape = self.walk.types.param_shape(param);

                shares_under(shape, &self.walk.reached, &param.r#type)
            })
    }

    /// Writes the functions the statements so far call, and those these functions call.
    pub fn write_functions(&mut self, imports: &mut GoImports, writer: &mut GoWriter) {
        while let Some(walked) = self.walk.next_function() {
            let type_name = self.walk.type_name(walked);
            let go_type = self.walk.schemas_name(type_name, imports);
            let function = self.walk.function_name(walked);
            let schema = match walked {
                WalkedType::Schema(id) => self.walk.schema(id),
                WalkedType::Enum(_) => None,
            };

            writer.blank_line();
            writer.line(&format!(
                "// {function} copies {VALUE} in depth: no change of the copy reaches it."
            ));
            writer.block(
                &format!("func {function}({VALUE} {go_type}) {go_type}"),
                |body| match schema {
                    Some(KnownSchemaRef::Object(object)) => self.object(object, imports, body),
                    Some(KnownSchemaRef::Union(union)) => self.union(union, imports, body),
                    // A map is refused where the schemas are written, and an enum is copied by an assignment.
                    Some(KnownSchemaRef::Map(_)) | None => body.line(&format!("return {VALUE}")),
                },
            );
        }
    }

    fn object(&mut self, object: &'run ObjectSchema, imports: &mut GoImports, body: &mut GoWriter) {
        for member in self.walk.members(&object.id, object) {
            apart(body, |statements| {
                self.copy_held(
                    &member.place,
                    member.shape,
                    member.type_use,
                    imports,
                    statements,
                );
            });
        }

        body.blank_line();
        body.line(&format!("return {VALUE}"));
    }

    fn union(&mut self, union: &'run UnionSchema, imports: &mut GoImports, body: &mut GoWriter) {
        let variants = self.walk.variants(&union.id, union, imports);

        body.switch(&format!("switch variant := {VALUE}.(type)"), |cases| {
            for (wrapper, schema_id) in variants {
                if !self.walk.reached.contains(schema_id) {
                    continue;
                }

                let clone = self.walk.function(WalkedType::Schema(schema_id));

                cases.case(&format!("case {wrapper}"), |case| {
                    case.line(&format!(
                        "variant.{WRAPPED_FIELD} = {clone}(variant.{WRAPPED_FIELD})"
                    ));
                    case.blank_line();
                    case.line("return variant");
                });
            }

            cases.case("default", |case| case.line(&format!("return {VALUE}")));
        });
    }

    fn copy_held(
        &mut self,
        place: &Place,
        shape: Shape,
        type_use: &'run TypeUse,
        imports: &mut GoImports,
        writer: &mut GoWriter,
    ) {
        if !shares_under(shape, &self.walk.reached, type_use) {
            return;
        }

        let held = self.walk.held(place, shape, type_use);
        let Some(condition) = held.condition else {
            self.copy_value(place, type_use, imports, writer);

            return;
        };

        writer.block(&format!("if {condition}"), |body| {
            self.copy_present(place, &held.place, shape, type_use, imports, body);
        });
    }

    /// Writes the copy of `held`, the value behind the pointer or the option at `place`.
    fn copy_present(
        &mut self,
        place: &Place,
        held: &Place,
        shape: Shape,
        type_use: &'run TypeUse,
        imports: &mut GoImports,
        body: &mut GoWriter,
    ) {
        let copied = self.copied(held, type_use, imports);
        let source = copied.as_deref().unwrap_or(held.text());
        let target = place.text();

        match shape {
            Shape::Value | Shape::NilValue => body.line(&format!("{target} = {source}")),
            Shape::Pointer => {
                body.line(&format!("{target} = new({source})"));

                if copied.is_none() {
                    self.copy_value(held, type_use, imports, body);
                }
            }
            Shape::Optional => {
                if copied.is_none() {
                    apart(body, |statements| {
                        self.copy_value(held, type_use, imports, statements);
                    });
                }

                imports.module(RUNTIME_PACKAGE);
                body.line(&format!("{target} = seampact.Some({source})"));
            }
            // Only an object is held so, and one expression copies it.
            Shape::OptionalPointer => {
                imports.module(RUNTIME_PACKAGE);
                body.line(&format!("{target} = seampact.Some(new({source}))"));
            }
        }
    }

    /// Writes the copy of a value that is there, in its place.
    fn copy_value(
        &mut self,
        place: &Place,
        type_use: &'run TypeUse,
        imports: &mut GoImports,
        writer: &mut GoWriter,
    ) {
        if let Some(copied) = self.copied(place, type_use, imports) {
            writer.line(&format!("{} = {copied}", place.text()));

            return;
        }

        let TypeUse::Array(array) = type_use else {
            return;
        };
        let item = place.item();
        let shape = self.walk.types.item_shape(&array.items);

        writer.line(&copied_list(place, imports));
        writer.block(
            &format!("for {} := range {}", place.index(), place.text()),
            |body| self.copy_held(&item, shape, &array.items, imports, body),
        );
    }

    /// The expression that copies the value at `place`; none for a list whose items need a copy too.
    fn copied(
        &mut self,
        place: &Place,
        type_use: &'run TypeUse,
        imports: &mut GoImports,
    ) -> Option<String> {
        let text = place.text();

        match type_use {
            TypeUse::Array(array) => {
                let shape = self.walk.types.item_shape(&array.items);

                if shares_under(shape, &self.walk.reached, &array.items) {
                    return None;
                }

                imports.standard(LISTS_PACKAGE);

                Some(format!("{LISTS_PACKAGE}.Clone({text})"))
            }
            TypeUse::Opaque(_) => Some(format!("{}.Clone()", place.operand())),
            TypeUse::Ref(reference) if self.walk.reached.contains(reference.schema.as_str()) => {
                let clone = self
                    .walk
                    .function(WalkedType::Schema(reference.schema.as_str()));

                Some(format!("{clone}({text})"))
            }
            _ => Some(text.to_owned()),
        }
    }
}

fn copied_list(place: &Place, imports: &mut GoImports) -> String {
    imports.standard(LISTS_PACKAGE);

    format!("{0} = {LISTS_PACKAGE}.Clone({0})", place.text())
}

/// Whether a plain copy of a value of `schema` still shares memory with it.
fn shares(types: GoTypes<'_>, reached: &ReachedSchemas<'_>, schema: &Schema) -> bool {
    match KnownSchemaRef::try_from(schema) {
        Ok(KnownSchemaRef::Object(object)) => object.properties.iter().any(|property| {
            let shape = types.member_shape(&object.id, property);

            shares_under(shape, reached, &property.r#type)
        }),
        Ok(KnownSchemaRef::Union(union)) => union
            .variants
            .iter()
            .any(|variant| reached.contains(variant.schema.as_str())),
        // Both are refused where the schemas are written.
        Ok(KnownSchemaRef::Map(_)) | Err(_) => false,
    }
}

fn shares_under(shape: Shape, reached: &ReachedSchemas<'_>, type_use: &TypeUse) -> bool {
    if matches!(shape, Shape::Pointer | Shape::OptionalPointer) {
        return true;
    }

    match type_use {
        TypeUse::Array(_) | TypeUse::Opaque(_) => true,
        TypeUse::Ref(reference) => reached.contains(reference.schema.as_str()),
        _ => false,
    }
}
