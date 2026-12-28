//! The `validate` module: for each schema and enum of a request, the function that checks a value and converts it, and
//! for each operation the one that validates its whole request.

mod operation_readers;

use indexmap::IndexMap;
use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, Direction, KnownSchemaRef, ObjectSchema, SchemaId, TypeUse};
use seampact_plan::SchemaDirection;
use seampact_plan::server_forms::{OPERATION_FIX, Refusals};
use seampact_plan::validators::{
    FieldPlan, ObjectPlan, ScalarBase, ScalarCheck, ScalarPlan, StringFormat, TypePlan, UnionPlan,
    UnknownKeys, ValidatorsLayout, plan_validators_with_written_forms,
};
use seampact_target::{IrLocation, NotGeneratedForm, TargetFailure};

use crate::portable_pattern::portable_pattern;
use crate::reader_text::{Reader, ReaderCall};
use crate::rust_names::RustNames;
use crate::rust_types::RustTypes;
use crate::rust_writer::{INDENT, LINE_WIDTH, RustWriter, one_line_fields, string_literal};

/// The forms the shared plan refuses for the other validators targets, and that the types of this library hold.
const WRITTEN_FORMS: &[NotGeneratedForm] = &[
    NotGeneratedForm::TypeNullable,
    NotGeneratedForm::SchemaUnion,
    NotGeneratedForm::SchemaRecursive,
    NotGeneratedForm::PropertyCodeName,
    NotGeneratedForm::EnumCodeNames,
];
const PATTERN_REFUSED_CODE: &str = "scalar.pattern.unsupported";
const RUNTIME_IMPORT: [&str; 3] = [
    "use ::seampact_runtime::{",
    "    BodyProofs, DecodedRequest, InputObject, InputValue, Invalid, Issues, Pattern,",
    "};",
];
const TYPES_IMPORT: &str = "use super::{operations, schemas};";
/// The runtime function that converts an object, up to the body of the closure it takes. It is called by its path: an
/// operation may have its name.
const CONVERSION_OPENING: &str = "::seampact_runtime::build_value(|| -> Result<Self, Invalid>";
const READER_SIGNATURE: &str =
    "fn from_input(value: &InputValue<'_>, issues: &mut Issues) -> Result<Self, Invalid>";
/// The names a reader gives to its own values.
const READER_NAMES: [&str; 4] = ["value", "issues", "object", "request"];
/// The columns a statement of a reader starts at.
const STATEMENT_INDENT: usize = 2 * INDENT.len();
/// 2^53, just past the integers the runtime reads.
const PAST_EVERY_INTEGER: f64 = 9_007_199_254_740_992.0;

/// The text of the `validate` module of `ir`: its enums, its objects, its unions, then its operations.
///
/// A form this library does not check is refused through `refusals`; the text is then empty. The names of `ir` were
/// planned without a refusal.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when `names` lacks a name of `ir`.
pub fn validate_module(
    ir: &ContractIr,
    names: &RustNames,
    refusals: &mut Refusals,
) -> Result<String, TargetFailure> {
    let collected = plan_validators_with_written_forms(ir, layout(ir, names), WRITTEN_FORMS)?;

    refusals.add_at_free_places(collected.refusals);

    if !refusals.is_empty() {
        return Ok(String::new());
    }

    let mut module = ValidateModule {
        ir,
        names,
        types: RustTypes::new(ir, names),
        refusals,
        patterns: IndexMap::new(),
        writer: RustWriter::new(),
    };

    for (enum_id, enumeration) in &ir.enums {
        if enumeration.directions.contains(&Direction::Input) {
            module.enumeration(enum_id.as_str())?;
        }
    }

    for schema in &collected.plan.schema_modules.input {
        if let Some(Ok(KnownSchemaRef::Object(object))) = ir
            .schemas
            .get(&schema.schema_id)
            .map(KnownSchemaRef::try_from)
        {
            module.object(&schema.schema_id, object, &schema.object)?;
        }
    }

    for union in &collected.plan.schema_modules.unions {
        if !input_directions(ir, &union.schema_id).is_empty() {
            module.union(union)?;
        }
    }

    let operation_plans = ir.operations.iter().zip(&collected.plan.operation_inputs);

    for (index, (operation, plan)) in operation_plans.enumerate() {
        module.operation(index, operation, plan)?;
    }

    if !module.refusals.is_empty() {
        return Ok(String::new());
    }

    Ok(module.finish())
}

/// The planned names, in the input direction alone: serde writes the replies.
fn layout(ir: &ContractIr, names: &RustNames) -> ValidatorsLayout {
    let schema_ids = ir.schemas.keys();

    ValidatorsLayout {
        schema_export_names: schema_ids
            .clone()
            .filter_map(|id| Some((id.clone(), names.schema_types.get(id.as_str())?.clone())))
            .collect(),
        schema_directions: schema_ids
            .map(|id| (id.clone(), input_directions(ir, id)))
            .collect(),
        operation_export_names: ir
            .operations
            .iter()
            .filter_map(|operation| {
                let function = names.operation_functions.get(operation.id.as_str())?;

                Some((operation.id.clone(), function.clone()))
            })
            .collect(),
    }
}

fn input_directions(ir: &ContractIr, schema_id: &SchemaId) -> Vec<SchemaDirection> {
    let directions = match ir.schemas.get(schema_id).map(KnownSchemaRef::try_from) {
        Some(Ok(KnownSchemaRef::Object(object))) => &object.directions,
        Some(Ok(KnownSchemaRef::Map(map))) => &map.directions,
        Some(Ok(KnownSchemaRef::Union(union))) => &union.directions,
        Some(Err(_)) | None => return Vec::new(),
    };

    if directions.contains(&Direction::Input) {
        vec![SchemaDirection::Input]
    } else {
        Vec::new()
    }
}

struct ValidateModule<'run> {
    ir: &'run ContractIr,
    names: &'run RustNames,
    types: RustTypes<'run>,
    refusals: &'run mut Refusals,
    /// The constant of each pattern, by its text for the `regex` crate.
    patterns: IndexMap<String, String>,
    writer: RustWriter,
}

impl ValidateModule<'_> {
    fn enumeration(&mut self, enum_id: &str) -> Result<(), InternalError> {
        let type_name = known_name(&self.names.enum_types, enum_id)?;
        let variants = known_name(&self.names.enum_variants, enum_id)?;

        self.reader_of(type_name, |body| {
            body.block_with_end(
                "value.one_of(issues, |text| match text",
                |arms| {
                    for (value, variant) in variants {
                        arms.line(&format!(
                            "{} => Some(Self::{variant}),",
                            string_literal(value)
                        ));
                    }

                    arms.line("_ => None,");
                },
                "})",
            );
        });

        Ok(())
    }

    fn object(
        &mut self,
        schema_id: &SchemaId,
        object: &ObjectSchema,
        plan: &ObjectPlan,
    ) -> Result<(), InternalError> {
        let type_name = known_name(&self.names.schema_types, schema_id.as_str())?;
        let field_names = known_name(&self.names.fields, schema_id.as_str())?;
        let at = IrLocation::schema_location(schema_id.as_str());
        let mut members = Vec::with_capacity(plan.fields.len());

        for (index, (field, property)) in plan.fields.iter().zip(&object.properties).enumerate() {
            let place = at.below_index("properties", index).below(&["type"]);
            let is_boxed = self.types.is_boxed(schema_id, property);

            members.push(Member {
                name: Some(known_name(field_names, &field.key)?),
                call: self.member_call(field, &property.r#type, is_boxed, &place)?,
            });
        }

        self.reader_of(type_name, |body| {
            body.line("let object = value.object(issues)?;");
            write_checks(body, &members);
            body.blank_line();

            if plan.unknown_keys == UnknownKeys::Refuse {
                write_unknown_refusal(body, &plan.fields);
                body.blank_line();
            }

            write_conversion(body, &values_of(&members));
        });

        Ok(())
    }

    fn union(&mut self, union: &UnionPlan) -> Result<(), InternalError> {
        let id = union.schema_id.as_str();
        let type_name = known_name(&self.names.schema_types, id)?;
        let names = known_name(&self.names.union_variants, id)?;
        let tag = string_literal(&union.tag_key);
        let mut variants = Vec::with_capacity(union.variants.len());

        for variant in &union.variants {
            variants.push((variant, known_name(names, &variant.tag)?));
        }

        self.reader_of(type_name, |body| {
            body.line(&format!("let tagged = value.tagged_by({tag});"));
            body.blank_line();
            body.block(&format!("match value.tag({tag}, issues)?"), |arms| {
                for (variant, name) in variants {
                    let arm = format!("{} =>", string_literal(&variant.tag));

                    arms.block(&arm, |arm| {
                        let read = format!("schemas::{}::from_input", variant.export_name);
                        let arguments = [
                            "issues".to_owned(),
                            "read".to_owned(),
                            format!("Self::{name}"),
                        ];

                        arm.binding("read", &read);
                        arm.blank_line();
                        arm.call("tagged.read_apart(", &arguments, ")");
                    });
                }

                arms.line(&format!("_ => Err(value.refuse_tag({tag}, issues)),"));
            });
        });

        Ok(())
    }

    /// Writes the reader of a type of the `schemas` module.
    fn reader_of(&mut self, type_name: &str, body: impl FnOnce(&mut RustWriter)) {
        self.writer.blank_line();
        self.writer
            .block(&format!("impl schemas::{type_name}"), |methods| {
                methods.block(READER_SIGNATURE, body);
            });
    }

    fn member_call(
        &mut self,
        field: &FieldPlan,
        type_use: &TypeUse,
        is_boxed: bool,
        at: &IrLocation,
    ) -> Result<ReaderCall, InternalError> {
        let (method, plan) = match (&field.r#type, field.optional) {
            (TypePlan::Nullable(plan), true) => ("optional_nullable", plan.as_ref()),
            (TypePlan::Unknown { nullable: true }, true) => {
                ("optional_nullable", &TypePlan::Unknown { nullable: false })
            }
            (plan, true) => ("optional", plan),
            (plan, false) => ("required", plan),
        };

        Ok(ReaderCall {
            opening: format!("object.{method}("),
            arguments: vec![string_literal(&field.key), "issues".to_owned()],
            reader: Box::new(self.reader(plan, type_use, is_boxed, at)?),
        })
    }

    fn reader(
        &mut self,
        plan: &TypePlan,
        type_use: &TypeUse,
        is_boxed: bool,
        at: &IrLocation,
    ) -> Result<Reader, InternalError> {
        Ok(match plan {
            TypePlan::Refused => {
                return Err(InternalError::new(
                    "a refused plan reached the validate module, which writes nothing after a refusal",
                ));
            }
            TypePlan::Unknown { nullable: true } => {
                Reader::Expression("value.json_or_null(issues).cloned()".to_owned())
            }
            TypePlan::Unknown { nullable: false } => {
                Reader::Expression("value.json(issues).cloned()".to_owned())
            }
            TypePlan::Schema { export_name, .. } if is_boxed => {
                Reader::Boxed(format!("schemas::{export_name}::from_input"))
            }
            TypePlan::Schema { export_name, .. } => {
                Reader::Function(format!("schemas::{export_name}::from_input"))
            }
            TypePlan::Enum { .. } => {
                let TypeUse::Enum(enumeration) = type_use else {
                    return Err(unlike_its_type());
                };
                let type_name = known_name(&self.names.enum_types, enumeration.r#enum.as_str())?;

                Reader::Function(format!("schemas::{type_name}::from_input"))
            }
            TypePlan::Array {
                items,
                min_items,
                max_items,
            } => {
                let TypeUse::Array(array) = type_use else {
                    return Err(unlike_its_type());
                };
                let place = at.below(&["items"]);

                Reader::Call(ReaderCall {
                    opening: "value.list(".to_owned(),
                    arguments: vec![item_range(*min_items, *max_items), "issues".to_owned()],
                    reader: Box::new(self.reader(items, &array.items, false, &place)?),
                })
            }
            TypePlan::Nullable(plan) => Reader::Call(ReaderCall {
                opening: "value.nullable(".to_owned(),
                arguments: vec!["issues".to_owned()],
                reader: Box::new(self.reader(plan, type_use, is_boxed, at)?),
            }),
            TypePlan::Scalar(scalar) => self.scalar_reader(scalar, at)?,
        })
    }

    fn scalar_reader(
        &mut self,
        scalar: &ScalarPlan,
        at: &IrLocation,
    ) -> Result<Reader, InternalError> {
        let (local, method, value) = match scalar.base {
            ScalarBase::String => ("text", "text", "text.to_owned()"),
            ScalarBase::Integer => ("number", "integer", "number"),
            ScalarBase::Number => ("number", "number", "number"),
            ScalarBase::Boolean => ("flag", "boolean", "flag"),
        };
        let mut checks = Vec::with_capacity(scalar.checks.len());

        for check in &scalar.checks {
            let Some(condition) = self.condition(check, scalar.base, at)? else {
                continue;
            };

            // The runtime knows when a number stands in for the one sent, which no step is checked on.
            checks.push(if matches!(check, ScalarCheck::MultipleOf { .. }) {
                format!("value.check_step({condition}, issues);")
            } else {
                let rule = string_literal(check.rule());

                format!("value.check({condition}, {rule}, issues);")
            });
        }

        if checks.is_empty() {
            let conversion = if scalar.base == ScalarBase::String {
                ".map(str::to_owned)"
            } else {
                ""
            };

            return Ok(Reader::Expression(format!(
                "value.{method}(issues){conversion}"
            )));
        }

        let mut statements = vec![
            format!("let {local} = value.{method}(issues)?;"),
            String::new(),
        ];

        statements.extend(checks);
        statements.extend([String::new(), format!("Ok({value})")]);

        Ok(Reader::Statements(statements))
    }

    /// What holds for a value that keeps `check`; none when every value does, or for a pattern refused here.
    fn condition(
        &mut self,
        check: &ScalarCheck,
        base: ScalarBase,
        at: &IrLocation,
    ) -> Result<Option<String>, InternalError> {
        Ok(match check {
            ScalarCheck::Format { format, .. } => Some(match format {
                StringFormat::Uuid => "::seampact_runtime::is_uuid(text)".to_owned(),
                StringFormat::DateTime => "::seampact_runtime::is_date_time(text)".to_owned(),
            }),
            // Every length is at least 0.
            ScalarCheck::MinLength { limit: 0, .. } => None,
            ScalarCheck::MinLength { limit, .. } => {
                Some(format!("text.chars().count() >= {limit}"))
            }
            ScalarCheck::MaxLength { limit, .. } => {
                Some(format!("text.chars().count() <= {limit}"))
            }
            ScalarCheck::Pattern { normalized, .. } => self
                .pattern_constant(normalized, at)
                .map(|constant| format!("{constant}.is_match(text)")),
            ScalarCheck::Minimum { literal } => {
                Some(format!("number >= {}", bound(literal, base, f64::ceil)?))
            }
            ScalarCheck::Maximum { literal } => {
                Some(format!("number <= {}", bound(literal, base, f64::floor)?))
            }
            ScalarCheck::ExclusiveMinimum { literal } => {
                Some(format!("number > {}", bound(literal, base, f64::floor)?))
            }
            ScalarCheck::ExclusiveMaximum { literal } => {
                Some(format!("number < {}", bound(literal, base, f64::ceil)?))
            }
            ScalarCheck::MultipleOf { integer_step, .. } => match integer_step.parse::<i64>() {
                // Every integer is a multiple of 1.
                Ok(1) => None,
                Ok(step) => Some(format!("number % {step} == 0")),
                // Zero is the only multiple of a step past every integer read.
                Err(_) => Some("number == 0".to_owned()),
            },
        })
    }

    fn pattern_constant(&mut self, normalized: &str, at: &IrLocation) -> Option<String> {
        let pattern = match portable_pattern(normalized) {
            Ok(pattern) => pattern,
            Err(error) => {
                self.refusals.add(
                    PATTERN_REFUSED_CODE,
                    format!(
                        "The pattern '{normalized}' does not compile in the `regex` crate, which checks it in Rust: {error}."
                    ),
                    OPERATION_FIX,
                    &at.below(&["refinements", "pattern"]),
                );

                return None;
            }
        };
        let next = format!("PATTERN_{}", self.patterns.len() + 1);

        Some(self.patterns.entry(pattern).or_insert(next).clone())
    }

    fn finish(self) -> String {
        let mut file = RustWriter::new();

        file.blank_line();

        for line in RUNTIME_IMPORT {
            file.line(line);
        }

        file.blank_line();
        file.line(TYPES_IMPORT);

        if !self.patterns.is_empty() {
            file.blank_line();
        }

        for (pattern, constant) in &self.patterns {
            let compiled = ReaderCall {
                opening: "Pattern::new(".to_owned(),
                arguments: Vec::new(),
                reader: Box::new(Reader::Function(string_literal(pattern))),
            };

            file.lines(&compiled.bound_to(&format!("static {constant}: Pattern ="), 0));
        }

        let readers = self.writer.finish();

        if !readers.is_empty() {
            file.blank_line();
        }

        format!("{}{readers}", file.finish())
    }
}

/// The names on the wire of the members `fields`, as literals.
fn keys_of(fields: &[FieldPlan]) -> Vec<String> {
    fields
        .iter()
        .map(|field| string_literal(&field.key))
        .collect()
}

/// Writes the call that refuses the members of `object` beside `fields`.
fn write_unknown_refusal(body: &mut RustWriter, fields: &[FieldPlan]) {
    let opening = "object.refuse_unknown_members(";

    body.call_with_array(opening, &keys_of(fields), "issues", ");");
}

/// Writes the call that reads each of `members`.
fn write_checks(body: &mut RustWriter, members: &[Member<'_>]) {
    for member in members {
        body.lines(&member.call.bound_to(&member.binding(), STATEMENT_INDENT));
    }
}

/// The fields of the struct value the reader of `members` converts to.
fn values_of<'members>(members: &'members [Member<'_>]) -> Vec<(&'members str, String)> {
    members.iter().filter_map(Member::value).collect()
}

/// Writes the struct value of a reader.
///
/// The runtime runs the conversion of the members in a frame of its own: without it, a nested body on a wide recursive
/// schema overflows a worker's stack.
fn write_conversion(body: &mut RustWriter, values: &[(&str, String)]) {
    if values.is_empty() {
        body.struct_value("Ok(Self", values, ")");

        return;
    }

    // `rustfmt` keeps the closure on the line of the call while all of it takes one line.
    if let Some(fields) = one_line_fields(values) {
        let line = format!("{CONVERSION_OPENING} {{ Ok(Self {{ {fields} }}) }})");

        if STATEMENT_INDENT + line.chars().count() <= LINE_WIDTH {
            body.line(&line);

            return;
        }
    }

    body.block_with_end(
        CONVERSION_OPENING,
        |conversion| conversion.struct_value("Ok(Self", values, ")"),
        "})",
    );
}

/// A member of an object: the field that keeps it, none for one that is only checked, and the call that reads it.
struct Member<'names> {
    name: Option<&'names str>,
    call: ReaderCall,
}

impl Member<'_> {
    /// The start of the statement that reads the member.
    fn binding(&self) -> String {
        match self.name {
            Some(name) => format!("let {} =", local(name)),
            None => "let _ =".to_owned(),
        }
    }

    /// The field and its value, once every member was read.
    fn value(&self) -> Option<(&str, String)> {
        self.name.map(|name| (name, format!("{}?", local(name))))
    }
}

/// The variable that holds the field `name`; no planned name ends with an underscore.
fn local(name: &str) -> String {
    if READER_NAMES.contains(&name) {
        return format!("{name}_");
    }

    name.to_owned()
}

fn item_range(min_items: Option<i64>, max_items: Option<i64>) -> String {
    let least = min_items.map(|count| count.to_string()).unwrap_or_default();
    let most = max_items
        .map(|count| format!("={count}"))
        .unwrap_or_default();

    format!("{least}..{most}")
}

/// A bound of the contract as a literal of the type of the value.
///
/// An integer compares with an integer: `round` gives the one that keeps the same values.
fn bound(
    written: &str,
    base: ScalarBase,
    round: impl FnOnce(f64) -> f64,
) -> Result<String, InternalError> {
    let bound: f64 = written.parse().map_err(|_| {
        InternalError::new(format!(
            "the bound '{written}' of the contract is no number"
        ))
    })?;

    if base != ScalarBase::Integer {
        return Ok(format!("{bound:?}"));
    }

    // No integer read reaches 2^53. Adding 0 removes the sign of a negative zero.
    let whole = round(bound).clamp(-PAST_EVERY_INTEGER, PAST_EVERY_INTEGER) + 0.0;

    Ok(format!("{whole:.0}"))
}

fn known_name<'names, Name>(
    names: &'names IndexMap<String, Name>,
    key: &str,
) -> Result<&'names Name, InternalError> {
    names.get(key).ok_or_else(|| {
        InternalError::new(format!(
            "the Rust names lack '{key}', which the contract declares"
        ))
    })
}

fn unlike_its_type() -> InternalError {
    InternalError::new("the plan of a value does not follow its type in the contract")
}
