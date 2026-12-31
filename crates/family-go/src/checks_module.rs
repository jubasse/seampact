//! The functions that check the values of a request and convert them, one per schema and enum, and the method that reads
//! the input of each operation.

mod operation_reads;

use std::collections::HashSet;

use indexmap::IndexMap;
use seampact_code_model::CheckedTypes;
use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, KnownSchemaRef, ObjectSchema, SchemaId, TypeUse};
use seampact_plan::SchemaDirection;
use seampact_plan::server_forms::{Delivery, OPERATION_FIX, Refusals};
use seampact_plan::validators::{
    FieldPlan, ObjectPlan, OperationInputPlan, ScalarBase, ScalarCheck, ScalarPlan, SchemaPlan,
    StringFormat, TypePlan, UnionPlan, UnknownKeys, ValidatorsLayout, bound_literal,
    plan_validators_with_written_forms,
};
use seampact_target::{IrLocation, NotGeneratedForm, TargetFailure};

pub(crate) use crate::checks_module::operation_reads::EarlyMember;
use crate::checks_module::operation_reads::quoted_keys;
use crate::go_file::GoImports;
use crate::go_literal::string_literal;
use crate::go_names::GoNames;
use crate::go_pattern::go_pattern;
use crate::go_types::{GoTypes, RUNTIME_PACKAGE, Shape};
use crate::go_value::one_per_line;
use crate::go_writer::GoWriter;
use crate::reached_schemas::ReachedSchemas;
use crate::schemas_module::WRAPPED_FIELD;
use crate::value_walk::{VALUE, ValueWalk, WalkedMember, WalkedType};

/// The forms the shared plan refuses for the other validators targets, and that the types of this library hold.
const WRITTEN_FORMS: &[NotGeneratedForm] = &[
    NotGeneratedForm::TypeNullable,
    NotGeneratedForm::SchemaUnion,
    NotGeneratedForm::SchemaRecursive,
    NotGeneratedForm::PropertyCodeName,
    NotGeneratedForm::EnumCodeNames,
];
const PATTERN_REFUSED_CODE: &str = "scalar.pattern.unsupported";
const REGEXP_PACKAGE: &str = "regexp";
/// The first word of the name of each function that reads a request. `check` is that of the functions that check a reply.
const REQUEST_VERB: &str = "read";
/// The first word of the name of each function that checks what a hook answers for the caller.
const PRINCIPAL_VERB: &str = "vet";
/// The parameter of each function: the value as it was sent, with its place.
const CURSOR: &str = "at";
/// The variable that holds a member of an object as it was sent.
const MEMBER: &str = "member";
/// The variable that holds an object as it was sent.
const OBJECT: &str = "object";
/// The parameter that names the members read outside the function of their object: the tag of a union, a proof.
const BESIDE: &str = "beside";
/// The target of a value that is checked and not kept.
const NOT_KEPT: &str = "_";

/// Writes the functions that check a value of a request against its schema and convert it, in one walk.
///
/// Each takes a `seampact.Cursor` and returns the type of the package `schemas`. A value it refuses is recorded in the
/// issues of the cursor and converts to the zero one, so the caller answers the issues before it reads the result.
#[derive(Debug)]
pub struct ReadFunctions<'run> {
    /// The input of each operation, in the order of the contract.
    operations: Vec<OperationInputPlan>,
    requests: SchemaReads<'run>,
    principals: SchemaReads<'run>,
    rules: RuleVariables,
}

/// The functions of the schemas in one direction.
#[derive(Debug)]
struct SchemaReads<'run> {
    /// Where the values come from, as the comment of each function says it.
    origin: &'static str,
    walk: ValueWalk<'run>,
    types: GoTypes<'run>,
    /// The plan of each object, until its function is written.
    objects: IndexMap<SchemaId, ObjectPlan>,
    /// The plan of each union, until its function is written.
    unions: IndexMap<SchemaId, UnionPlan>,
    /// The schemas whose function takes the names of members read outside it.
    with_members_beside: HashSet<&'run str>,
}

/// The package variables that hold the rules, shared by every function.
#[derive(Debug, Default)]
struct RuleVariables {
    /// The value of each rule, by the name of its variable.
    values: IndexMap<String, String>,
    /// The patterns, as Go writes them, in the order of their variables.
    patterns: Vec<String>,
}

/// Where the statements of a function go, with what they need around them.
struct Output<'out> {
    imports: &'out mut GoImports,
    refusals: &'out mut Refusals,
    rules: &'out mut RuleVariables,
    writer: &'out mut GoWriter,
}

/// A value under check.
#[derive(Clone, Copy)]
struct Sent<'plan> {
    plan: &'plan TypePlan,
    type_use: &'plan TypeUse,
    /// The variable of its cursor.
    cursor: &'plan str,
    /// The number of lists around it.
    depth: usize,
}

impl<'run> ReadFunctions<'run> {
    /// The functions of a package that imports `schemas` from `schemas_path`.
    ///
    /// A form of a request this library does not check is refused through `refusals`: no function is then asked for.
    /// The names of `ir` were planned without a refusal.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when `names` lacks a name of `ir`.
    pub fn try_new(
        ir: &'run ContractIr,
        names: &'run GoNames,
        schemas_path: &'run str,
        refusals: &mut Refusals,
    ) -> Result<Self, TargetFailure> {
        let collected = plan_validators_with_written_forms(ir, layout(ir, names), WRITTEN_FORMS)?;
        let modules = collected.plan.schema_modules;

        refusals.add_at_free_places(collected.refusals);

        let requests = SchemaReads {
            origin: "of a request",
            walk: ValueWalk::new(
                REQUEST_VERB,
                ir,
                names,
                schemas_path,
                ReachedSchemas::default(),
            ),
            types: GoTypes::beside_schemas(ir, names, schemas_path),
            objects: objects_by_id(modules.input),
            unions: unions_by_id(&modules.unions),
            with_members_beside: with_members_beside(ir),
        };
        let principals = SchemaReads {
            origin: "a hook answered",
            walk: ValueWalk::new(
                PRINCIPAL_VERB,
                ir,
                names,
                schemas_path,
                ReachedSchemas::default(),
            ),
            types: GoTypes::beside_schemas(ir, names, schemas_path),
            objects: objects_by_id(modules.output),
            unions: unions_by_id(&modules.unions),
            // A member the schema does not name is left out of a principal, not refused.
            with_members_beside: HashSet::new(),
        };

        Ok(Self {
            operations: collected.plan.operation_inputs,
            requests,
            principals,
            rules: RuleVariables::default(),
        })
    }

    /// The name of the function that reads the schema `schema_id`, written by [`Self::write_functions`].
    ///
    /// # Errors
    ///
    /// [`InternalError`] for a schema without a name.
    pub fn schema(&mut self, schema_id: &SchemaId) -> Result<String, InternalError> {
        self.requests.schema(schema_id)
    }

    /// The name of the function that checks a principal of the schema `schema_id`, written by [`Self::write_functions`].
    ///
    /// It reads what the app answers, not what a client sends: a member or an enum value the contract does not name
    /// passes.
    ///
    /// # Errors
    ///
    /// [`InternalError`] for a schema without a name.
    pub fn principal(&mut self, schema_id: &SchemaId) -> Result<String, InternalError> {
        self.principals.schema(schema_id)
    }

    /// Writes the functions asked for so far with those they call, below the variables of their rules.
    ///
    /// # Errors
    ///
    /// [`InternalError`] when a plan does not follow its schema.
    pub fn write_functions(
        &mut self,
        imports: &mut GoImports,
        refusals: &mut Refusals,
        writer: &mut GoWriter,
    ) -> Result<(), InternalError> {
        let mut functions = GoWriter::new();
        let mut output = Output {
            imports,
            refusals,
            rules: &mut self.rules,
            writer: &mut functions,
        };

        self.requests.write_functions(&mut output)?;
        self.principals.write_functions(&mut output)?;

        for (name, rule) in &self.rules.values {
            writer.blank_line();
            writer.line(&format!("var {name} = {rule}"));
        }

        writer.blank_line();
        writer.line(&functions.finish());

        Ok(())
    }
}

impl<'run> SchemaReads<'run> {
    fn schema(&mut self, schema_id: &SchemaId) -> Result<String, InternalError> {
        let (id, _) = self
            .walk
            .names
            .schema_types
            .get_key_value(schema_id.as_str())
            .ok_or_else(unlike_its_schema)?;

        Ok(self.walk.function(WalkedType::Schema(id)))
    }

    fn write_functions(&mut self, output: &mut Output<'_>) -> Result<(), InternalError> {
        while let Some(walked) = self.walk.next_function() {
            self.write_function(walked, output)?;
        }

        Ok(())
    }

    fn write_function(
        &mut self,
        walked: WalkedType<'run>,
        output: &mut Output<'_>,
    ) -> Result<(), InternalError> {
        let function = self.walk.function_name(walked);
        let type_name = self.walk.type_name(walked);
        let go_type = self.walk.schemas_name(type_name, output.imports);
        let mut body = GoWriter::new();
        let mut inside = Output {
            imports: &mut *output.imports,
            refusals: &mut *output.refusals,
            rules: &mut *output.rules,
            writer: &mut body,
        };
        let beside_parameter = match walked {
            WalkedType::Schema(id) if self.with_members_beside.contains(id) => ", beside ...string",
            _ => "",
        };

        match walked {
            WalkedType::Enum(id) => self.enumeration(id, type_name, &go_type, &mut inside)?,
            WalkedType::Schema(id) => match self.walk.schema(id) {
                Some(KnownSchemaRef::Object(object)) => {
                    self.object(object, &go_type, &mut inside)?;
                }
                Some(KnownSchemaRef::Union(union)) => self.union(&union.id, &mut inside)?,
                // The package `schemas` refuses a map and an unknown kind.
                Some(KnownSchemaRef::Map(_)) | None => inside.writer.line("return nil"),
            },
        }

        let body = body.finish();

        output.imports.module(RUNTIME_PACKAGE);
        output.writer.blank_line();
        output.writer.line(&format!(
            "// {function} checks a {type_name} {} and converts it.",
            self.origin
        ));
        output.writer.block(
            &format!("func {function}({CURSOR} seampact.Cursor{beside_parameter}) {go_type}"),
            |function| function.line(body.trim_end_matches('\n')),
        );

        Ok(())
    }

    fn enumeration(
        &mut self,
        id: &str,
        type_name: &str,
        go_type: &str,
        output: &mut Output<'_>,
    ) -> Result<(), InternalError> {
        let values: Vec<String> = self
            .walk
            .names
            .enum_constants
            .get(id)
            .ok_or_else(unlike_its_schema)?
            .keys()
            .map(|value| string_literal(value))
            .collect();
        let rule = format!("enum{type_name}");

        output
            .rules
            .values
            .insert(rule.clone(), one_per_line("seampact.OneOf(", &values, ")"));
        output
            .writer
            .line(&format!("return {go_type}({CURSOR}.Enum({rule}))"));

        Ok(())
    }

    fn object(
        &mut self,
        object: &'run ObjectSchema,
        go_type: &str,
        output: &mut Output<'_>,
    ) -> Result<(), InternalError> {
        let plan = self
            .objects
            .swap_remove(&object.id)
            .ok_or_else(unlike_its_schema)?;
        let members = self.walk.members(&object.id, object);
        let place = IrLocation::schema_location(object.id.as_str());

        output.writer.line(&format!("var {VALUE} {go_type}"));
        output.writer.blank_line();
        // Go refuses a variable nothing reads: an object without a member whose unknown members pass.
        let object_variable = if plan.fields.is_empty() && plan.unknown_keys != UnknownKeys::Refuse
        {
            "_"
        } else {
            OBJECT
        };

        output
            .writer
            .line(&format!("{object_variable}, isObject := {CURSOR}.Object()"));
        output.writer.block("if !isObject", |refused| {
            refused.line(&format!("return {VALUE}"));
        });

        for (index, (field, member)) in plan.fields.iter().zip(&members).enumerate() {
            let at = place.below_index("properties", index).below(&["type"]);

            output.writer.blank_line();
            self.member(OBJECT, field, member, &at, output)?;
        }

        output.writer.blank_line();

        if plan.unknown_keys == UnknownKeys::Refuse {
            let known = quoted_keys(&plan.fields);

            output.writer.line(&unknown_refusal(
                OBJECT,
                &known,
                self.with_members_beside.contains(object.id.as_str()),
            ));
            output.writer.blank_line();
        }

        output.writer.line(&format!("return {VALUE}"));

        Ok(())
    }

    /// Writes the check of a member of the object the variable `object` holds.
    fn member(
        &mut self,
        object: &str,
        field: &FieldPlan,
        member: &WalkedMember<'run>,
        at: &IrLocation,
        output: &mut Output<'_>,
    ) -> Result<(), InternalError> {
        let access = if field.optional {
            "Optional"
        } else {
            "Required"
        };
        let present = format!(
            "if {MEMBER}, isPresent := {object}.{access}({}); isPresent",
            string_literal(&field.key)
        );
        let (plan, allows_null) = without_null(&field.r#type);
        let sent = Sent {
            plan,
            type_use: member.type_use,
            cursor: MEMBER,
            depth: 0,
        };
        let target = member.place.text();
        let is_not_null = format!("!{MEMBER}.IsNull()");
        let mut block = GoWriter::new();
        let mut inside = Output {
            imports: &mut *output.imports,
            refusals: &mut *output.refusals,
            rules: &mut *output.rules,
            writer: &mut block,
        };

        self.assign(target, member.shape, sent, at, &mut inside)?;

        let assignment = block.finish();
        let assignment = assignment.trim_end_matches('\n');
        let null_type = match member.shape {
            Shape::Value | Shape::NilValue | Shape::Pointer => None,
            Shape::Optional => Some(""),
            Shape::OptionalPointer => Some("*"),
        };

        match (allows_null, null_type) {
            (false, _) => output
                .writer
                .block(&present, |found| found.line(assignment)),
            (true, None) => output
                .writer
                .block(&format!("{present} && {is_not_null}"), |found| {
                    found.line(assignment);
                }),
            (true, Some(pointer)) => {
                let held =
                    self.types
                        .plain_type(member.type_use, at, output.imports, output.refusals);

                output.writer.block(&present, |found| {
                    found.line(&format!("{target} = seampact.Null[{pointer}{held}]()"));
                    found.blank_line();
                    found.block(&format!("if {is_not_null}"), |value| value.line(assignment));
                });
            }
        }

        Ok(())
    }

    /// Writes the statements that check `sent`, which is not `null`, and keep it in `target`.
    fn assign(
        &mut self,
        target: &str,
        shape: Shape,
        sent: Sent<'_>,
        at: &IrLocation,
        output: &mut Output<'_>,
    ) -> Result<(), InternalError> {
        let value = self.value(sent, at, output)?;
        let held = match shape {
            Shape::Value | Shape::NilValue => value,
            Shape::Pointer => format!("new({value})"),
            Shape::Optional => format!("seampact.Some({value})"),
            Shape::OptionalPointer => format!("seampact.Some(new({value}))"),
        };

        output.writer.line(&format!("{target} = {held}"));

        Ok(())
    }

    /// The expression that checks `sent` and converts it, below the statements it needs first.
    fn value(
        &mut self,
        sent: Sent<'_>,
        at: &IrLocation,
        output: &mut Output<'_>,
    ) -> Result<String, InternalError> {
        let cursor = sent.cursor;

        Ok(match sent.plan {
            // Nothing is written after a refusal.
            TypePlan::Refused => format!("{cursor}.JSON()"),
            TypePlan::Nullable(_) => return Err(unlike_its_schema()),
            TypePlan::Unknown { .. } => {
                output
                    .writer
                    .block(&format!("if {cursor}.IsNull()"), |null| {
                        null.line(&format!("{cursor}.Refuse(\"type\")"));
                    });
                output.writer.blank_line();

                format!("{cursor}.JSON()")
            }
            TypePlan::Enum {
                open_members: true, ..
            } => {
                let walked = self.declared(sent.type_use)?;
                let name = self.walk.type_name(walked);
                let go_type = self.walk.schemas_name(name, output.imports);

                format!("{go_type}({cursor}.Text())")
            }
            TypePlan::Schema { .. } | TypePlan::Enum { .. } => {
                let walked = self.declared(sent.type_use)?;

                format!("{}({cursor})", self.walk.function(walked))
            }
            TypePlan::Array {
                items,
                min_items,
                max_items,
            } => {
                let list = self.list(items, sent, at, output)?;

                refuse_length(sent, *min_items, *max_items, output.writer);

                list
            }
            TypePlan::Scalar(scalar) => scalar_value(scalar, cursor, at, output)?,
        })
    }

    /// The schema or the enum `type_use` names.
    fn declared(&self, type_use: &TypeUse) -> Result<WalkedType<'run>, InternalError> {
        let names = self.walk.names;

        let walked = match type_use {
            TypeUse::Ref(reference) => names
                .schema_types
                .get_key_value(reference.schema.as_str())
                .map(|(id, _)| WalkedType::Schema(id)),
            TypeUse::Enum(enumeration) => names
                .enum_types
                .get_key_value(enumeration.r#enum.as_str())
                .map(|(id, _)| WalkedType::Enum(id)),
            _ => None,
        };

        walked.ok_or_else(unlike_its_schema)
    }

    /// Writes the loop that reads the items of a list; gives the variable that holds them.
    ///
    /// The length is refused after the items, in the order of the other servers.
    fn list(
        &mut self,
        item_plan: &TypePlan,
        list: Sent<'_>,
        at: &IrLocation,
        output: &mut Output<'_>,
    ) -> Result<String, InternalError> {
        let TypeUse::Array(array) = list.type_use else {
            return Err(unlike_its_schema());
        };
        let place = at.below(&["items"]);
        let item_type = self
            .types
            .type_text(&array.items, &place, output.imports, output.refusals);
        let [items, values, index, item] =
            ["items", "values", "index", "item"].map(|name| nested(name, list.depth));
        let (plan, allows_null) = without_null(item_plan);
        let mut block = GoWriter::new();
        let mut inside = Output {
            imports: &mut *output.imports,
            refusals: &mut *output.refusals,
            rules: &mut *output.rules,
            writer: &mut block,
        };
        let sent = Sent {
            plan,
            type_use: &array.items,
            cursor: &item,
            depth: list.depth + 1,
        };

        self.assign(
            &format!("{values}[{index}]"),
            self.types.item_shape(&array.items),
            sent,
            &place,
            &mut inside,
        )?;

        let assignment = block.finish();
        let assignment = assignment.trim_end_matches('\n');
        let writer = &mut *output.writer;

        writer.line(&format!("{items} := {}.Items()", list.cursor));
        writer.line(&format!("{values} := make([]{item_type}, len({items}))"));
        writer.blank_line();
        writer.block(&format!("for {index}, {item} := range {items}"), |each| {
            if allows_null {
                each.block(&format!("if !{item}.IsNull()"), |value| {
                    value.line(assignment);
                });
            } else {
                each.line(assignment);
            }
        });
        writer.blank_line();

        Ok(values)
    }

    /// Writes the choice of the variant by the tag of the object.
    fn union(&mut self, id: &SchemaId, output: &mut Output<'_>) -> Result<(), InternalError> {
        let union = self.unions.swap_remove(id).ok_or_else(unlike_its_schema)?;
        let tag = string_literal(&union.tag_key);
        let known_beside = if self.with_members_beside.contains(id.as_str()) {
            format!(", append({BESIDE}, {tag})...")
        } else {
            format!(", {tag}")
        };
        let wrappers = self
            .walk
            .names
            .union_variants
            .get(id.as_str())
            .ok_or_else(unlike_its_schema)?;
        let mut variants = Vec::with_capacity(union.variants.len());

        for (index, variant) in union.variants.iter().enumerate() {
            if !matches!(
                self.walk.schema(variant.schema_id.as_str()),
                Some(KnownSchemaRef::Object(_))
            ) {
                output.refusals.waiting(
                    "schema.union.variant",
                    "A variant that is no object",
                    &IrLocation::schema_location(id.as_str()).below_index("variants", index),
                    Delivery::Consumer,
                );
            }

            let name = wrappers.get(&variant.tag).ok_or_else(unlike_its_schema)?;
            let wrapper = self.walk.schemas_name(name, output.imports);
            let read = self.schema(&variant.schema_id)?;
            let known_beside = if self
                .with_members_beside
                .contains(variant.schema_id.as_str())
            {
                known_beside.as_str()
            } else {
                ""
            };

            variants.push((
                format!("case {}", string_literal(&variant.tag)),
                format!("return {wrapper}{{{WRAPPED_FIELD}: {read}({CURSOR}{known_beside})}}"),
            ));
        }

        let writer = &mut *output.writer;

        writer.line(&format!("object, isObject := {CURSOR}.Object()"));
        writer.block("if !isObject", |refused| refused.line("return nil"));
        writer.blank_line();
        writer.line(&format!("tag, isPresent := object.Optional({tag})"));
        writer.block("if !isPresent", |refused| {
            refused.line(&format!("object.RefuseMember({tag}, \"oneOf\")"));
            refused.blank_line();
            refused.line("return nil");
        });
        writer.blank_line();
        // `Text` would refuse another value as `type` too.
        writer.block("if tag.JSON().Kind() == '\"'", |text| {
            text.switch("switch tag.Text()", |cases| {
                for (label, result) in &variants {
                    cases.case(label, |case| case.line(result));
                }
            });
        });
        writer.blank_line();
        writer.line("tag.Refuse(\"oneOf\")");
        writer.blank_line();
        writer.line("return nil");

        Ok(())
    }
}

/// The expression that checks a scalar and converts it.
fn scalar_value(
    scalar: &ScalarPlan,
    cursor: &str,
    at: &IrLocation,
    output: &mut Output<'_>,
) -> Result<String, InternalError> {
    let mut rules = Vec::with_capacity(scalar.checks.len());

    for check in &scalar.checks {
        rules.extend(scalar_rule(check, scalar.base, at, output)?);
    }

    let method = match scalar.base {
        _ if is_date_time(scalar) => "DateTime",
        ScalarBase::String => "Text",
        ScalarBase::Integer => "Integer",
        ScalarBase::Number => "Number",
        ScalarBase::Boolean => "Boolean",
    };

    Ok(format!("{cursor}.{method}({})", rules.join(", ")))
}

/// The variable of the rule `check`; none when every value keeps it, or for a pattern refused here.
fn scalar_rule(
    check: &ScalarCheck,
    base: ScalarBase,
    at: &IrLocation,
    output: &mut Output<'_>,
) -> Result<Option<String>, InternalError> {
    let (constructor, argument) = match check {
        ScalarCheck::Format {
            format: StringFormat::Uuid,
            ..
        } => ("UUID", String::new()),
        // The method that reads a date-time checks its format, and every length is at least 0.
        ScalarCheck::Format {
            format: StringFormat::DateTime,
            ..
        }
        | ScalarCheck::MinLength { limit: 0, .. } => return Ok(None),
        ScalarCheck::MinLength { limit, .. } => ("MinLength", limit.to_string()),
        ScalarCheck::MaxLength { limit, .. } => ("MaxLength", limit.to_string()),
        ScalarCheck::Pattern { normalized, .. } => {
            return Ok(pattern_rule(normalized, at, output));
        }
        ScalarCheck::Minimum { literal } => ("Minimum", bound_literal(literal, base, f64::ceil)?),
        ScalarCheck::Maximum { literal } => ("Maximum", bound_literal(literal, base, f64::floor)?),
        ScalarCheck::ExclusiveMinimum { literal } => (
            "ExclusiveMinimum",
            bound_literal(literal, base, f64::floor)?,
        ),
        ScalarCheck::ExclusiveMaximum { literal } => {
            ("ExclusiveMaximum", bound_literal(literal, base, f64::ceil)?)
        }
        // Every integer is a multiple of 1.
        ScalarCheck::MultipleOf { integer_step, .. } if integer_step == "1" => return Ok(None),
        ScalarCheck::MultipleOf { integer_step, .. } => ("MultipleOf", integer_step.clone()),
    };
    let compares_numbers = !matches!(constructor, "UUID" | "MinLength" | "MaxLength");
    let (type_argument, type_word) = match base {
        _ if !compares_numbers => ("", ""),
        ScalarBase::Integer => ("[int64]", ""),
        _ => ("[float64]", "Number"),
    };
    let value = if constructor == "MultipleOf" {
        string_literal(&argument)
    } else {
        argument.clone()
    };
    let name = format!(
        "rule{constructor}{type_word}{}",
        argument
            .replace('-', "Minus")
            .replace('.', "Point")
            .replace('e', "E")
    );

    output.rules.values.insert(
        name.clone(),
        format!("seampact.{constructor}{type_argument}({value})"),
    );

    Ok(Some(name))
}

/// The variable of the rule a pattern gives; none for one Go does not compile, which is refused.
fn pattern_rule(normalized: &str, at: &IrLocation, output: &mut Output<'_>) -> Option<String> {
    let pattern = match go_pattern(normalized) {
        Ok(pattern) => pattern,
        Err(reason) => {
            output.refusals.add(
                PATTERN_REFUSED_CODE,
                format!(
                    "The pattern '{normalized}' does not compile in the `regexp` package, which checks it in Go: {reason}."
                ),
                OPERATION_FIX,
                &at.below(&["refinements", "pattern"]),
            );

            return None;
        }
    };
    let patterns = &mut output.rules.patterns;
    let index = patterns
        .iter()
        .position(|earlier| *earlier == pattern)
        .unwrap_or_else(|| {
            patterns.push(pattern.clone());

            patterns.len() - 1
        });
    let name = format!("rulePattern{}", index + 1);

    output.imports.standard(REGEXP_PACKAGE);
    output.rules.values.insert(
        name.clone(),
        format!(
            "seampact.Pattern(regexp.MustCompile({}))",
            string_literal(&pattern)
        ),
    );

    Some(name)
}

fn objects_by_id(schemas: Vec<SchemaPlan>) -> IndexMap<SchemaId, ObjectPlan> {
    schemas
        .into_iter()
        .map(|schema| (schema.schema_id, schema.object))
        .collect()
}

fn unions_by_id(unions: &[UnionPlan]) -> IndexMap<SchemaId, UnionPlan> {
    unions
        .iter()
        .map(|union| (union.schema_id.clone(), union.clone()))
        .collect()
}

/// The variants of a union, whose tag the union reads, and the bodies sent with a proof.
fn with_members_beside(ir: &ContractIr) -> HashSet<&str> {
    let variants = ir.schemas.values().flat_map(|schema| {
        let variants = match KnownSchemaRef::try_from(schema) {
            Ok(KnownSchemaRef::Union(union)) => union.variants.as_slice(),
            _ => &[],
        };

        variants.iter().map(|variant| variant.schema.as_str())
    });
    let bodies = ir.operations.iter().filter_map(|operation| {
        let input = operation.input.as_ref()?;

        input.proofs.as_ref().filter(|proofs| !proofs.is_empty())?;

        match &input.schema {
            TypeUse::Ref(reference) => Some(reference.schema.as_str()),
            _ => None,
        }
    });

    variants.chain(bodies).collect()
}

/// The planned names. A principal is read in the output direction, and any schema the boundary checks may be one.
fn layout(ir: &ContractIr, names: &GoNames) -> ValidatorsLayout {
    let checked = CheckedTypes::new(ir);
    let schema_ids = ir.schemas.keys();

    ValidatorsLayout {
        schema_export_names: schema_ids
            .clone()
            .filter_map(|id| Some((id.clone(), names.schema_types.get(id.as_str())?.clone())))
            .collect(),
        schema_directions: schema_ids
            .map(|id| {
                let directions = if checked.has_schema(id) {
                    vec![SchemaDirection::Input, SchemaDirection::Output]
                } else {
                    Vec::new()
                };

                (id.clone(), directions)
            })
            .collect(),
        // No text of the plan names an operation: its id stands for the name.
        operation_export_names: ir
            .operations
            .iter()
            .map(|operation| (operation.id.clone(), operation.id.to_string()))
            .collect(),
    }
}

/// The plan of a value once `null` is told apart, and whether `null` is allowed.
fn without_null(plan: &TypePlan) -> (&TypePlan, bool) {
    match plan {
        TypePlan::Nullable(plan) => (plan, true),
        TypePlan::Unknown { nullable } => (&TypePlan::Unknown { nullable: false }, *nullable),
        _ => (plan, false),
    }
}

fn is_date_time(scalar: &ScalarPlan) -> bool {
    scalar.checks.iter().any(|check| {
        matches!(
            check,
            ScalarCheck::Format {
                format: StringFormat::DateTime,
                ..
            }
        )
    })
}

/// The call that refuses the members of `object` beside `known`, and beside those its caller names when there may
/// be.
fn unknown_refusal(object: &str, known: &[String], has_members_beside: bool) -> String {
    let names = known.join(", ");
    let arguments = match (has_members_beside, known.is_empty()) {
        (false, _) => names,
        (true, true) => format!("{BESIDE}..."),
        (true, false) => format!("append({BESIDE}, {names})..."),
    };

    format!("{object}.RefuseUnknown({arguments})")
}

/// Writes the refusal of a list by its length. A value that is no list has nil items, and its own refusal.
fn refuse_length(
    list: Sent<'_>,
    min_items: Option<i64>,
    max_items: Option<i64>,
    writer: &mut GoWriter,
) {
    let items = nested("items", list.depth);
    let refusals = [
        min_items.filter(|least| *least > 0).map(|least| {
            (
                format!("{items} != nil && len({items}) < {least}"),
                "minItems",
            )
        }),
        max_items.map(|most| (format!("len({items}) > {most}"), "maxItems")),
    ];

    for (condition, rule) in refusals.into_iter().flatten() {
        writer.block(&format!("if {condition}"), |refused| {
            refused.line(&format!("{}.Refuse(\"{rule}\")", list.cursor));
        });
        writer.blank_line();
    }
}

/// The variable `name` of a list inside `depth` others.
fn nested(name: &str, depth: usize) -> String {
    if depth == 0 {
        return name.to_owned();
    }

    format!("{name}{}", depth + 1)
}

fn unlike_its_schema() -> InternalError {
    InternalError::new(
        "the plan of a request does not follow the schemas and the names it was made from",
    )
}
