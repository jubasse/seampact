//! The `rules` module: the trait of the app's own input rules, and the names the fields of each input have on the wire.

use indexmap::IndexSet;
use seampact_ir::{ContractIr, KnownSchemaRef, KnownTypeUseRef, Operation, Param, TypeUse};
use seampact_plan::server_forms::handler_headers;

use crate::rust_expression::Expression;
use crate::rust_names::{InputPartNames, RustNames};
use crate::rust_writer::{RustWriter, string_literal};

const RUNTIME_IMPORT: &str = "\
use ::seampact_runtime::{InputNames, RequestPart, Violation, WireFields, WireMember, WireShape};";
const OPERATIONS_IMPORT: &str = "use super::operations;";
const RESULT_TYPE: &str = "\
/// The rules an input breaks, none when it is accepted. An error is a failure of the rule itself: the api's 500.
pub type InputRuleResult = Result<Vec<Violation>, Box<dyn ::std::error::Error + Send + Sync>>;";
const TRAIT_DOC: &str = "\
/// The app's own rules on the input of each operation, checked once the contract accepts it.
///
/// A method the app does not write accepts every input.";
const NO_RULES: &str = "\
/// No rule: accepts every input.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoRules;";
/// The whole of a value no pointer enters: a scalar, or a union, whose members depend on its variant.
const VALUE_SHAPE: &str = "WireShape::Value";
const MAP_SHAPE: &str = "WireShape::Map";

/// The name a parameter of the contract has in the pointer of an issue.
type WireName = fn(&str) -> String;

/// The text of the `rules` module of `ir`: a method and a table of names per operation that takes an input.
///
/// A relayed operation has none, so a rule on it does not compile: its public operation has its own rules.
/// A form this library does not write is refused where the `schemas` and `operations` modules write its type.
#[must_use]
pub fn rules_module(ir: &ContractIr, names: &RustNames) -> String {
    let mut module = RulesModule {
        ir,
        names,
        schemas: IndexSet::new(),
        writer: RustWriter::new(),
    };

    module.writer.line(RUNTIME_IMPORT);
    module.writer.blank_line();
    module.writer.line(OPERATIONS_IMPORT);
    module.writer.blank_line();
    module.writer.line(RESULT_TYPE);

    // A name `RustNames` lacks was refused there.
    if let Some(trait_name) = &names.input_rules_trait {
        module.rules_trait(trait_name);
    }

    for operation in ir.operations.iter().filter(|each| takes_input_rules(each)) {
        module.operation_names(operation);
    }

    module.schema_names();

    module.writer.finish()
}

/// Whether the handler of `operation` reads something a rule can refuse, so the trait has a method for it.
#[must_use]
pub fn takes_input_rules(operation: &Operation) -> bool {
    let params = &operation.params;
    let has_input = !params.path.is_empty()
        || !params.query.is_empty()
        || !handler_headers(operation).is_empty()
        || operation.input.is_some();

    has_input && operation.relays.is_none()
}

struct RulesModule<'run> {
    ir: &'run ContractIr,
    names: &'run RustNames,
    /// The object schemas an input holds, by id, in the order they are met.
    schemas: IndexSet<String>,
    writer: RustWriter,
}

impl RulesModule<'_> {
    fn rules_trait(&mut self, trait_name: &str) {
        self.writer.blank_line();
        self.writer.line(TRAIT_DOC);

        let header = format!("pub trait {trait_name}: Send + Sync + 'static");
        let (ir, names) = (self.ir, self.names);

        self.writer.block(&header, |body| {
            for operation in ir.operations.iter().filter(|each| takes_input_rules(each)) {
                let id = operation.id.as_str();

                if let (Some(function), Some(input)) = (
                    names.operation_functions.get(id),
                    names.operation_inputs.get(id),
                ) {
                    body.blank_line();
                    rule_method(body, id, function, &input.input);
                }
            }
        });
        self.writer.blank_line();
        self.writer.line(NO_RULES);
        self.writer.blank_line();
        self.writer
            .block(&format!("impl {trait_name} for NoRules"), |_| {});
    }

    fn operation_names(&mut self, operation: &Operation) {
        let id = operation.id.as_str();
        let Some(input) = self.names.operation_inputs.get(id) else {
            return;
        };
        let params = &operation.params;
        let headers = handler_headers(operation);
        let mut parts = Vec::new();

        for (variant, names, params, wire_name) in [
            (
                "Path",
                &input.path,
                params.path.iter().collect(),
                str::to_owned as WireName,
            ),
            (
                "Query",
                &input.query,
                params.query.iter().collect(),
                str::to_owned,
            ),
            // The case the boundary gives a header in its own issues.
            ("Headers", &input.headers, headers, str::to_ascii_lowercase),
        ] {
            if let Some(names) = names {
                self.part_names(names, params, wire_name);
                parts.push(part_entry(variant, object_shape(&names.table)));
            }
        }

        if let Some(input) = &operation.input {
            let shape = self.shape(&input.schema);

            parts.push(part_entry("Body", shape));
        }

        let value = Expression::call("InputNames::new", vec![Expression::borrowed_array(parts)]);

        self.writer.blank_line();
        self.writer.line(&format!(
            "/// Where the fields of the input of `{id}` are on the wire, for `violations_from` of the runtime."
        ));
        value.write_after(
            &mut self.writer,
            &format!("pub static {}: InputNames =", input.table),
        );
    }

    fn part_names(&mut self, names: &InputPartNames, params: Vec<&Param>, wire_name: WireName) {
        let mut members = Vec::with_capacity(params.len());

        for param in params {
            if let Some(field) = names.fields.get(&param.name) {
                let shape = self.shape(&param.r#type);

                members.push(wire_member(field, &wire_name(&param.name), shape));
            }
        }

        self.fields_table(&names.table, members);
    }

    /// Writes the table of each object an input holds, those its own members hold included.
    fn schema_names(&mut self) {
        let ir = self.ir;
        let mut written = 0;

        while let Some(schema_id) = self.schemas.get_index(written).cloned() {
            written += 1;

            let (Some(Ok(KnownSchemaRef::Object(object))), Some(table), Some(fields)) = (
                ir.schemas
                    .get(schema_id.as_str())
                    .map(KnownSchemaRef::try_from),
                self.names.schema_tables.get(&schema_id),
                self.names.fields.get(&schema_id),
            ) else {
                continue;
            };
            let mut members = Vec::with_capacity(object.properties.len());

            for property in &object.properties {
                if let Some(field) = fields.get(&property.name) {
                    let shape = self.shape(&property.r#type);

                    members.push(wire_member(field, &property.name, shape));
                }
            }

            self.fields_table(table, members);
        }
    }

    fn fields_table(&mut self, table: &str, members: Vec<Expression>) {
        let value = Expression::call("WireFields::new", vec![Expression::borrowed_array(members)]);

        self.writer.blank_line();
        value.write_after(&mut self.writer, &format!("static {table}: WireFields ="));
    }

    /// What a pointer can enter in a value of `type_use`.
    fn shape(&mut self, type_use: &TypeUse) -> Expression {
        match KnownTypeUseRef::try_from(type_use) {
            Ok(KnownTypeUseRef::Array(array)) => {
                let items = self.shape(&array.items);

                Expression::call("WireShape::List", vec![items.borrowed()])
            }
            Ok(KnownTypeUseRef::Ref(reference)) => self.schema_shape(reference.schema.as_str()),
            Ok(
                KnownTypeUseRef::Scalar(_)
                | KnownTypeUseRef::Enum(_)
                | KnownTypeUseRef::Opaque(_)
                | KnownTypeUseRef::File(_),
            )
            | Err(_) => Expression::text(VALUE_SHAPE),
        }
    }

    /// The shape of a schema. One the contract does not declare was refused where its type is written.
    fn schema_shape(&mut self, schema_id: &str) -> Expression {
        let schema = self.ir.schemas.get(schema_id).map(KnownSchemaRef::try_from);

        match schema {
            Some(Ok(KnownSchemaRef::Object(_))) => {
                let Some(table) = self.names.schema_tables.get(schema_id) else {
                    return Expression::text(VALUE_SHAPE);
                };

                self.schemas.insert(schema_id.to_owned());

                object_shape(table)
            }
            Some(Ok(KnownSchemaRef::Map(_))) => Expression::text(MAP_SHAPE),
            Some(Ok(KnownSchemaRef::Union(_)) | Err(_)) | None => Expression::text(VALUE_SHAPE),
        }
    }
}

/// Writes the method that holds the app's rules on one operation.
fn rule_method(body: &mut RustWriter, id: &str, function: &str, input: &str) {
    let answer = "impl ::std::future::Future<Output = InputRuleResult> + Send";

    body.line(&format!("/// The rules on the input of `{id}`."));
    body.line(&format!("fn {function}("));
    body.indented(|parameters| {
        parameters.line("&self,");
        parameters.line(&format!("input: &operations::{input},"));
    });
    body.block(&format!(") -> {answer}"), |statements| {
        // The parameter keeps the name an app reads in its own method, without a warning here.
        statements.line("let _ = input;");
        statements.blank_line();
        statements.line("async { Ok(Vec::new()) }");
    });
}

fn part_entry(variant: &str, shape: Expression) -> Expression {
    Expression::tuple(vec![
        Expression::text(format!("RequestPart::{variant}")),
        shape,
    ])
}

fn wire_member(field: &str, wire_name: &str, shape: Expression) -> Expression {
    let texts = [field, wire_name].map(|text| Expression::Text(string_literal(text)));

    Expression::call(
        "WireMember::new",
        texts.into_iter().chain([shape]).collect(),
    )
}

fn object_shape(table: &str) -> Expression {
    Expression::call(
        "WireShape::Object",
        vec![Expression::text(table).borrowed()],
    )
}
