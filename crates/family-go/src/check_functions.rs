//! The functions that refuse a value of the package `schemas` that Go compiles and the contract does not allow: an enum
//! value it does not list, and a union that holds no variant.

use std::collections::HashSet;

use seampact_ir::{
    ContractIr, KnownSchemaRef, ObjectSchema, Property, Schema, SchemaId, TypeUse, UnionSchema,
};
use seampact_json::escape_pointer;

use crate::go_file::GoImports;
use crate::go_literal::string_literal;
use crate::go_names::GoNames;
use crate::go_types::Shape;
use crate::go_writer::GoWriter;
use crate::reached_schemas::ReachedSchemas;
use crate::schemas_module::WRAPPED_FIELD;
use crate::value_walk::{Place, VALUE, ValueWalk, WalkedType, apart};

const VERB: &str = "check";
const ERRORS_PACKAGE: &str = "errors";
const FORMAT_PACKAGE: &str = "fmt";
/// `maxNestingDepth` of Go's `encoding/json/jsontext`: the objects and lists around a value its encoder still writes.
const MAX_NESTING_DEPTH: usize = 10_000;

/// The unexported `check<Type>` functions of a package beside `schemas`: those its checks call, and no other.
///
/// Each returns an error whose text starts with the JSON pointer of the refused value, without the value itself, which
/// may be a secret.
#[derive(Debug)]
pub struct CheckFunctions<'run> {
    walk: ValueWalk<'run>,
    /// The reached schemas that lead back to themselves. Their functions count their depth, since a value that holds
    /// itself has no end.
    recursive: HashSet<&'run str>,
}

/// Where a check is written, as the error of a refused value names it.
#[derive(Debug, Clone)]
struct Pointer {
    /// The text before the indexes.
    text: String,
    /// The variables of the loops around the check, each an index of the pointer.
    indexes: Vec<String>,
    counting: Counting,
}

/// Whether a check is written in a function that counts its depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Counting {
    None,
    Depth,
}

impl<'run> CheckFunctions<'run> {
    /// The functions of a package that imports `schemas` from `schemas_path`.
    #[must_use]
    pub fn new(ir: &'run ContractIr, names: &'run GoNames, schemas_path: &'run str) -> Self {
        let reached = ReachedSchemas::of(ir, holds_a_check);
        let recursive = ir
            .schemas
            .keys()
            .map(SchemaId::as_str)
            .filter(|id| reached.contains(id) && leads_back(ir, id))
            .collect();

        Self {
            walk: ValueWalk::new(VERB, ir, names, schemas_path, reached),
            recursive,
        }
    }

    /// Writes the statements that return an error when the value of `type_use` at `place` holds one the contract does
    /// not allow; none when Go's type refuses them all. The error's text is `context`, then the JSON pointer.
    pub fn check(
        &mut self,
        place: &Place,
        type_use: &'run TypeUse,
        context: &str,
        imports: &mut GoImports,
        writer: &mut GoWriter,
    ) {
        let shape = self.walk.types.item_shape(type_use);
        let pointer = Pointer {
            text: context.to_owned(),
            indexes: Vec::new(),
            counting: Counting::None,
        };

        apart(writer, |statements| {
            self.check_held(place, shape, type_use, &pointer, imports, statements);
        });
    }

    /// Writes the statements of [`Self::check`] for a list of `items` that no type use of the contract holds, as the
    /// body of a reply.
    pub(crate) fn check_items(
        &mut self,
        place: &Place,
        items: &'run TypeUse,
        context: &str,
        imports: &mut GoImports,
        writer: &mut GoWriter,
    ) {
        if !leads_to_a_check(&self.walk.reached, items) {
            return;
        }

        let pointer = Pointer {
            text: context.to_owned(),
            indexes: Vec::new(),
            counting: Counting::None,
        };

        apart(writer, |statements| {
            self.check_each(place, items, &pointer, imports, statements);
        });
    }

    fn check_each(
        &mut self,
        place: &Place,
        items: &'run TypeUse,
        pointer: &Pointer,
        imports: &mut GoImports,
        writer: &mut GoWriter,
    ) {
        let shape = self.walk.types.item_shape(items);
        let item = pointer.item(place);

        writer.block(
            &format!("for {} := range {}", place.index(), place.text()),
            |body| self.check_held(&place.item(), shape, items, &item, imports, body),
        );
    }

    /// Writes the functions the statements so far call, and those these functions call.
    pub fn write_functions(&mut self, imports: &mut GoImports, writer: &mut GoWriter) {
        let mut counts_depth = false;

        while let Some(walked) = self.walk.next_function() {
            let counting = self.counting(walked);

            counts_depth |= counting == Counting::Depth;
            self.write_function(walked, counting, imports, writer);
        }

        if counts_depth {
            write_depth_limit(imports, writer);
        }
    }

    fn write_function(
        &mut self,
        walked: WalkedType<'run>,
        counting: Counting,
        imports: &mut GoImports,
        writer: &mut GoWriter,
    ) {
        let go_type = self.walk.schemas_name(self.walk.type_name(walked), imports);
        let function = self.walk.function_name(walked);
        let depth = match counting {
            Counting::None => "",
            Counting::Depth => ", depth int",
        };

        writer.blank_line();
        writer.line(&format!(
            "// {function} refuses what the contract does not allow in {VALUE}."
        ));
        writer.block(
            &format!("func {function}({VALUE} {go_type}{depth}) error"),
            |body| match walked {
                WalkedType::Enum(id) => self.enumeration(id, imports, body),
                WalkedType::Schema(id) => match self.walk.schema(id) {
                    Some(KnownSchemaRef::Object(object)) => {
                        self.object(object, counting, imports, body);
                    }
                    Some(KnownSchemaRef::Union(union)) => {
                        self.union(union, counting, imports, body);
                    }
                    // A map is refused where the schemas are written.
                    Some(KnownSchemaRef::Map(_)) | None => body.line("return nil"),
                },
            },
        );
    }

    fn enumeration(&self, id: &str, imports: &mut GoImports, body: &mut GoWriter) {
        let constants: Vec<String> = self
            .walk
            .names
            .enum_constants
            .get(id)
            .into_iter()
            .flat_map(|constants| constants.values())
            .map(|constant| self.walk.schemas_name(constant, imports))
            .collect();
        let type_name = self.walk.type_name(WalkedType::Enum(id));

        body.switch(&format!("switch {VALUE}"), |cases| {
            cases.case(&format!("case {}", constants.join(", ")), |case| {
                case.line("return nil");
            });
        });
        body.blank_line();
        body.line(&refusal(
            &format!("the value is not in the enum {type_name}"),
            imports,
        ));
    }

    fn object(
        &mut self,
        object: &'run ObjectSchema,
        counting: Counting,
        imports: &mut GoImports,
        body: &mut GoWriter,
    ) {
        if counting == Counting::Depth {
            body.block("if depth > maxNestingDepth", |refused| {
                refused.line("return errNestedTooDeep");
            });
            body.blank_line();
        }

        for member in self.walk.members(&object.id, object) {
            let pointer = Pointer {
                text: format!("/{}", escape_pointer(member.name)),
                indexes: Vec::new(),
                counting,
            };

            apart(body, |statements| {
                self.check_held(
                    &member.place,
                    member.shape,
                    member.type_use,
                    &pointer,
                    imports,
                    statements,
                );
            });
        }

        body.blank_line();
        body.line("return nil");
    }

    fn union(
        &mut self,
        union: &'run UnionSchema,
        counting: Counting,
        imports: &mut GoImports,
        body: &mut GoWriter,
    ) {
        // A variant is in the same JSON object as its union, so it is no deeper. A union outside the cycle of its
        // variant is where the count starts.
        let variant_depth = match counting {
            Counting::None => "1",
            Counting::Depth => "depth",
        };
        let variants = self.walk.variants(&union.id, union, imports);
        let type_name = self.walk.type_name(WalkedType::Schema(union.id.as_str()));

        body.switch(&format!("switch variant := {VALUE}.(type)"), |cases| {
            for (wrapper, schema_id) in variants {
                let checked = if self.walk.reached.contains(schema_id) {
                    self.call(
                        WalkedType::Schema(schema_id),
                        &format!("variant.{WRAPPED_FIELD}"),
                        variant_depth,
                    )
                } else {
                    "nil".to_owned()
                };
                let result = format!("return {checked}");

                cases.case(&format!("case {wrapper}"), |case| case.line(&result));
                cases.case(&format!("case *{wrapper}"), |case| {
                    case.block("if variant != nil", |present| present.line(&result));
                });
            }
        });
        body.blank_line();
        body.line(&refusal(
            &format!("the value is not a variant of the union {type_name}"),
            imports,
        ));
    }

    fn check_held(
        &mut self,
        place: &Place,
        shape: Shape,
        type_use: &'run TypeUse,
        pointer: &Pointer,
        imports: &mut GoImports,
        writer: &mut GoWriter,
    ) {
        if !leads_to_a_check(&self.walk.reached, type_use) {
            return;
        }

        let held = self.walk.held(place, shape, type_use);
        let Some(condition) = held.condition else {
            self.check_value(&held.place, type_use, pointer, imports, writer);

            return;
        };

        writer.block(&format!("if {condition}"), |body| {
            self.check_value(&held.place, type_use, pointer, imports, body);
        });
    }

    /// Writes the check of a value that is there.
    fn check_value(
        &mut self,
        place: &Place,
        type_use: &'run TypeUse,
        pointer: &Pointer,
        imports: &mut GoImports,
        writer: &mut GoWriter,
    ) {
        let walked = match type_use {
            TypeUse::Array(array) => {
                self.check_each(place, &array.items, pointer, imports, writer);

                return;
            }
            TypeUse::Enum(enumeration) => WalkedType::Enum(enumeration.r#enum.as_str()),
            TypeUse::Ref(reference) => WalkedType::Schema(reference.schema.as_str()),
            _ => return,
        };
        let next_depth = match pointer.counting {
            Counting::None => "1",
            Counting::Depth => "depth+1",
        };
        let call = self.call(walked, place.text(), next_depth);
        let is_counted = self.counting(walked) == Counting::Depth;

        writer.block(&format!("if err := {call}; err != nil"), |refused| {
            refused.line(&if is_counted && pointer.counting == Counting::Depth {
                pointer.return_below_depth(imports)
            } else {
                pointer.return_wrapped(imports)
            });
        });
    }

    /// The call of the function of `walked` for `argument`, at `depth` when it counts it.
    fn call(&mut self, walked: WalkedType<'run>, argument: &str, depth: &str) -> String {
        let function = self.walk.function(walked);

        match self.counting(walked) {
            Counting::None => format!("{function}({argument})"),
            Counting::Depth => format!("{function}({argument}, {depth})"),
        }
    }

    fn counting(&self, walked: WalkedType<'_>) -> Counting {
        match walked {
            WalkedType::Schema(id) if self.recursive.contains(id) => Counting::Depth,
            WalkedType::Schema(_) | WalkedType::Enum(_) => Counting::None,
        }
    }
}

impl Pointer {
    /// The pointer of an item of the list at `place`.
    fn item(&self, place: &Place) -> Self {
        let mut item = self.clone();

        item.indexes.push(place.index());

        item
    }

    fn return_wrapped(&self, imports: &mut GoImports) -> String {
        if self.text.is_empty() && self.indexes.is_empty() {
            return "return err".to_owned();
        }

        let error = self.formatted("Errorf", "%w", Some("err"), imports);

        format!("return {error}")
    }

    /// The return in a function that counts its depth: the error of the limit gets no pointer.
    fn return_below_depth(&self, imports: &mut GoImports) -> String {
        let pointer = if self.indexes.is_empty() {
            string_literal(&self.text)
        } else {
            self.formatted("Sprintf", "", None, imports)
        };

        format!("return belowPointer({pointer}, err)")
    }

    /// The call of `function` of `fmt` with this pointer, then `verb` for `last`.
    fn formatted(
        &self,
        function: &str,
        verb: &str,
        last: Option<&str>,
        imports: &mut GoImports,
    ) -> String {
        imports.standard(FORMAT_PACKAGE);

        let text = self.text.replace('%', "%%");
        let indexes = "/%d".repeat(self.indexes.len());
        let mut arguments = vec![string_literal(&format!("{text}{indexes}{verb}"))];

        arguments.extend(self.indexes.iter().cloned());
        arguments.extend(last.map(str::to_owned));

        format!("{FORMAT_PACKAGE}.{function}({})", arguments.join(", "))
    }
}

/// Writes what the functions that count their depth share.
fn write_depth_limit(imports: &mut GoImports, writer: &mut GoWriter) {
    imports.standard(ERRORS_PACKAGE);
    imports.standard(FORMAT_PACKAGE);

    writer.blank_line();
    writer
        .line("// maxNestingDepth is the depth past which encoding/json refuses to write a value.");
    writer.line(&format!("const maxNestingDepth = {MAX_NESTING_DEPTH}"));
    writer.blank_line();
    writer.line("// errNestedTooDeep refuses a value before its check exhausts the stack, which ends the process.");
    writer.line(&format!(
        "var errNestedTooDeep = {ERRORS_PACKAGE}.New({})",
        string_literal(&format!(
            ": the value nests more than {MAX_NESTING_DEPTH} levels, or holds itself"
        ))
    ));
    writer.blank_line();
    writer.line("// belowPointer adds the step that led to err, except to errNestedTooDeep, whose pointer would have");
    writer.line("// thousands of steps.");
    writer.block(
        "func belowPointer(pointer string, err error) error",
        |body| {
            body.block(
                &format!("if {ERRORS_PACKAGE}.Is(err, errNestedTooDeep)"),
                |limit| limit.line("return err"),
            );
            body.blank_line();
            body.line(&format!(
                "return {FORMAT_PACKAGE}.Errorf(\"%s%w\", pointer, err)"
            ));
        },
    );
}

/// The return of an error that ends the pointer with `reason`.
fn refusal(reason: &str, imports: &mut GoImports) -> String {
    imports.standard(ERRORS_PACKAGE);

    format!(
        "return {ERRORS_PACKAGE}.New({})",
        string_literal(&format!(": {reason}"))
    )
}

/// Whether Go's type of `schema` holds a value the contract does not allow.
fn holds_a_check(reached: &ReachedSchemas<'_>, schema: &Schema) -> bool {
    match KnownSchemaRef::try_from(schema) {
        Ok(KnownSchemaRef::Object(object)) => object
            .properties
            .iter()
            .any(|property| leads_to_a_check(reached, &property.r#type)),
        Ok(KnownSchemaRef::Union(_)) => true,
        // Both are refused where the schemas are written.
        Ok(KnownSchemaRef::Map(_)) | Err(_) => false,
    }
}

fn leads_to_a_check(reached: &ReachedSchemas<'_>, type_use: &TypeUse) -> bool {
    match type_use {
        TypeUse::Enum(_) => true,
        TypeUse::Array(array) => leads_to_a_check(reached, &array.items),
        TypeUse::Ref(reference) => reached.contains(reference.schema.as_str()),
        _ => false,
    }
}

/// Whether a value of the schema `id` may hold another one of it, by any way.
fn leads_back(ir: &ContractIr, id: &str) -> bool {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut pending = held_schemas(ir, id);

    while let Some(held) = pending.pop() {
        if held == id {
            return true;
        }

        if seen.insert(held) {
            pending.extend(held_schemas(ir, held));
        }
    }

    false
}

/// The schemas a value of the schema `id` holds directly or in a list.
fn held_schemas<'run>(ir: &'run ContractIr, id: &str) -> Vec<&'run str> {
    match ir.schemas.get(id).map(KnownSchemaRef::try_from) {
        Some(Ok(KnownSchemaRef::Object(object))) => {
            object.properties.iter().filter_map(held_schema).collect()
        }
        Some(Ok(KnownSchemaRef::Union(union))) => union
            .variants
            .iter()
            .map(|variant| variant.schema.as_str())
            .collect(),
        Some(Ok(KnownSchemaRef::Map(_)) | Err(_)) | None => Vec::new(),
    }
}

fn held_schema(property: &Property) -> Option<&str> {
    let mut type_use = &property.r#type;

    while let TypeUse::Array(array) = type_use {
        type_use = &array.items;
    }

    match type_use {
        TypeUse::Ref(reference) => Some(reference.schema.as_str()),
        _ => None,
    }
}
