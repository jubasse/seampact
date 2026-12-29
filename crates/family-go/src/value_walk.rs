//! The way through a value of the package `schemas`: which types a walk enters, the function of each, and the Go
//! expressions that lead to what a value holds.

use indexmap::IndexSet;
use seampact_ir::{ContractIr, KnownSchemaRef, ObjectSchema, SchemaId, TypeUse, UnionSchema};

use crate::go_file::GoImports;
use crate::go_names::GoNames;
use crate::go_types::{GoTypes, Shape};
use crate::go_writer::GoWriter;
use crate::reached_schemas::ReachedSchemas;
use crate::schemas_module::SCHEMAS_PACKAGE;

/// The variable that takes the value of a `seampact.Optional`.
const HELD: &str = "held";
/// The parameter of a function of a walk.
pub(crate) const VALUE: &str = "value";

/// A Go expression that can be read and assigned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    text: String,
    /// The number of loops around the place, which gives each its own index.
    pub(crate) depth: usize,
}

impl Place {
    /// The variable or the field `text`, outside any loop.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            depth: 0,
        }
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// The place as the operand of a selector or of an index.
    pub(crate) fn operand(&self) -> String {
        if self.text.starts_with('*') {
            format!("({})", self.text)
        } else {
            self.text.clone()
        }
    }

    /// The variable of the loop over the list at this place.
    pub(crate) fn index(&self) -> String {
        match self.depth {
            0 => "index".to_owned(),
            depth => format!("index{}", depth + 1),
        }
    }

    /// An item of the list at this place.
    pub(crate) fn item(&self) -> Self {
        Self {
            text: format!("{}[{}]", self.operand(), self.index()),
            depth: self.depth + 1,
        }
    }

    fn beside(&self, text: String) -> Self {
        Self {
            text,
            depth: self.depth,
        }
    }
}

/// The value a place holds, once its presence is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Held {
    /// The condition of an `if` under which there is a value.
    pub(crate) condition: Option<String>,
    pub(crate) place: Place,
}

/// A type of the package `schemas` that has a function in a walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum WalkedType<'run> {
    /// The schema with this id.
    Schema(&'run str),
    /// The enum with this id.
    Enum(&'run str),
}

/// A member of an object, as a walk meets it.
#[derive(Debug, Clone)]
pub(crate) struct WalkedMember<'run> {
    /// The member's name in the JSON.
    pub(crate) name: &'run str,
    pub(crate) place: Place,
    pub(crate) shape: Shape,
    pub(crate) type_use: &'run TypeUse,
}

/// The types one kind of function goes through, and the functions asked for so far.
#[derive(Debug)]
pub(crate) struct ValueWalk<'run> {
    pub(crate) ir: &'run ContractIr,
    pub(crate) names: &'run GoNames,
    pub(crate) types: GoTypes<'run>,
    /// The schemas a function of the walk has something to do for.
    pub(crate) reached: ReachedSchemas<'run>,
    /// The first word of each function's name.
    verb: &'static str,
    /// The import path of the package `schemas`.
    schemas_path: &'run str,
    /// The types whose function was asked for.
    functions: IndexSet<WalkedType<'run>>,
    written: usize,
}

impl<'run> ValueWalk<'run> {
    pub(crate) fn new(
        verb: &'static str,
        ir: &'run ContractIr,
        names: &'run GoNames,
        schemas_path: &'run str,
        reached: ReachedSchemas<'run>,
    ) -> Self {
        Self {
            ir,
            names,
            types: GoTypes::new(ir, names),
            reached,
            verb,
            schemas_path,
            functions: IndexSet::new(),
            written: 0,
        }
    }

    /// The name of the function of `walked`, which is written later.
    pub(crate) fn function(&mut self, walked: WalkedType<'run>) -> String {
        self.functions.insert(walked);

        self.function_name(walked)
    }

    /// The next type whose function was asked for and is not written yet.
    pub(crate) fn next_function(&mut self) -> Option<WalkedType<'run>> {
        let next = self.functions.get_index(self.written).copied()?;

        self.written += 1;

        Some(next)
    }

    pub(crate) fn function_name(&self, walked: WalkedType<'_>) -> String {
        format!("{}{}", self.verb, self.type_name(walked))
    }

    /// The name of `walked` in the package `schemas`. One without a name was refused there, so no file is written.
    pub(crate) fn type_name(&self, walked: WalkedType<'_>) -> &'run str {
        let name = match walked {
            WalkedType::Schema(id) => self.names.schema_types.get(id),
            WalkedType::Enum(id) => self.names.enum_types.get(id),
        };

        name.map_or("", String::as_str)
    }

    /// `name` of the package `schemas`, as another package writes it.
    pub(crate) fn schemas_name(&self, name: &str, imports: &mut GoImports) -> String {
        imports.module(self.schemas_path);

        format!("{SCHEMAS_PACKAGE}.{name}")
    }

    pub(crate) fn schema(&self, id: &str) -> Option<KnownSchemaRef<'run>> {
        KnownSchemaRef::try_from(self.ir.schemas.get(id)?).ok()
    }

    /// The members of `object`, held by the parameter of its function.
    pub(crate) fn members(
        &self,
        schema_id: &SchemaId,
        object: &'run ObjectSchema,
    ) -> Vec<WalkedMember<'run>> {
        let Some(fields) = self.names.fields.get(schema_id.as_str()) else {
            return Vec::new();
        };

        object
            .properties
            .iter()
            .filter_map(|property| {
                Some(WalkedMember {
                    name: &property.name,
                    place: Place::new(&format!("{VALUE}.{}", fields.get(&property.name)?)),
                    shape: self.types.member_shape(schema_id, property),
                    type_use: &property.r#type,
                })
            })
            .collect()
    }

    /// The wrapper of each variant of `union`, with the id of the schema it wraps.
    pub(crate) fn variants(
        &self,
        schema_id: &SchemaId,
        union: &'run UnionSchema,
        imports: &mut GoImports,
    ) -> Vec<(String, &'run str)> {
        let Some(wrappers) = self.names.union_variants.get(schema_id.as_str()) else {
            return Vec::new();
        };

        union
            .variants
            .iter()
            .filter_map(|variant| {
                let wrapper = self.schemas_name(wrappers.get(&variant.tag)?, imports);

                Some((wrapper, variant.schema.as_str()))
            })
            .collect()
    }

    /// What `place` holds under `shape`.
    pub(crate) fn held(&self, place: &Place, shape: Shape, type_use: &TypeUse) -> Held {
        let text = place.text();
        let is_union = self.is_union(type_use);
        let taken = format!("{HELD}, ok := {}.Get(); ok", place.operand());
        let taken_and_not_nil = format!("{taken} && {HELD} != nil");
        let is_not_nil = format!("{text} != nil");

        let (condition, held) = match shape {
            Shape::NilValue if is_union => (Some(is_not_nil), place.clone()),
            // A nil list and a nil JSON text hold nothing to go through.
            Shape::Value | Shape::NilValue => (None, place.clone()),
            Shape::Pointer => (Some(is_not_nil), place.beside(format!("*{text}"))),
            Shape::Optional if is_union => (Some(taken_and_not_nil), place.beside(HELD.to_owned())),
            Shape::Optional => (Some(taken), place.beside(HELD.to_owned())),
            Shape::OptionalPointer => (Some(taken_and_not_nil), place.beside(format!("*{HELD}"))),
        };

        Held {
            condition,
            place: held,
        }
    }

    fn is_union(&self, type_use: &TypeUse) -> bool {
        let TypeUse::Ref(reference) = type_use else {
            return false;
        };

        matches!(
            self.schema(reference.schema.as_str()),
            Some(KnownSchemaRef::Union(_))
        )
    }
}

/// Writes `statements` between blank lines when they take several lines.
pub(crate) fn apart(writer: &mut GoWriter, statements: impl FnOnce(&mut GoWriter)) {
    let mut group = GoWriter::new();

    statements(&mut group);

    let text = group.finish();
    let text = text.trim_end();

    if text.is_empty() {
        return;
    }

    let has_several_lines = text.contains('\n');

    if has_several_lines {
        writer.blank_line();
    }

    writer.line(text);

    if has_several_lines {
        writer.blank_line();
    }
}
