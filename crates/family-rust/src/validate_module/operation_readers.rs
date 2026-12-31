//! The readers of the `operations` types, and the function that validates the whole request of an operation.

use indexmap::{IndexMap, IndexSet};
use seampact_code_model::is_nullable;
use seampact_diagnostics::InternalError;
use seampact_ir::{
    ContractIr, Direction, Operation, OperationInput, Param, Requirement, ValueSourceIn,
};
use seampact_plan::paging::{PagingEntry, paging_entry};
use seampact_plan::validators::{BodyPlan, ObjectPlan, OperationInputPlan, UnknownKeys};
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use super::{
    Member, STATEMENT_INDENT, ValidateModule, keys_of, known_name, values_of, write_checks,
    write_conversion, write_unknown_refusal,
};
use crate::reader_text::ReaderCall;
use crate::rust_names::InputPartNames;
use crate::rust_types::RustTypes;
use crate::rust_writer::{INDENT, LINE_WIDTH, RustWriter, string_literal};

const FROM_REQUEST: &str =
    "fn from_request(request: &DecodedRequest, issues: &mut Issues) -> Result<Self, Invalid>";
const CHECK_HEADERS: &str = "fn check_headers(request: &DecodedRequest, issues: &mut Issues)";
const CHECK_PROOFS: &str = "fn check_proofs(object: &InputObject<'_>, issues: &mut Issues)";
/// The widest arguments `rustfmt` leaves side by side once a call is broken (`short_array_element_width_threshold`).
const SHORT_ARGUMENT_WIDTH: usize = 10;
const REQUEST_PARAMETER: &str = "request: &DecodedRequest";

/// A part of a request beside its body, whose members have names.
struct RequestPart<'run> {
    /// The runtime function that gives the part, which is also the field of the input that holds it.
    field: &'static str,
    declared: &'run [Param],
    plan: &'run ObjectPlan,
    at: IrLocation,
}

/// How the reader of an input goes through one part of the request.
enum PartRead<'run> {
    /// The type of the part reads it, into the field of the input.
    Typed {
        field: &'static str,
        type_name: &'run str,
    },
    /// The part declares no member, and refuses each one sent.
    RefuseAll { field: &'static str },
    /// The handler reads none of these headers, which are checked all the same.
    CheckHeaders(Vec<Member<'run>>),
}

/// The calls that read a body and check the proofs beside its members.
struct BodyRead<'run> {
    call: ReaderCall,
    proof_keys: Vec<String>,
    proof_checks: Vec<Member<'run>>,
}

impl<'run> ValidateModule<'run> {
    /// Writes the readers of the input of `operation`, then its function.
    pub(super) fn operation(
        &mut self,
        index: usize,
        operation: &'run Operation,
        plan: &'run OperationInputPlan,
    ) -> Result<(), InternalError> {
        let names = self.names;
        let input = known_name(&names.operation_inputs, operation.id.as_str())?;
        let function = known_name(&names.operation_functions, operation.id.as_str())?;
        let at = IrLocation::operation_location(index, operation.id.clone());
        let params_at = at.below(&["params"]);
        let mut parts = Vec::new();

        if let Some(path) = &plan.path {
            let part = RequestPart {
                field: "path",
                declared: &operation.params.path,
                plan: path,
                at: params_at.below(&["path"]),
            };

            parts.push(self.part(&part, input.path.as_ref())?);

            if let Some(names) = &input.path {
                self.path_member_readers(operation, &part, names)?;
            }
        }

        let query = RequestPart {
            field: "query",
            declared: &operation.params.query,
            plan: &plan.query,
            at: params_at.below(&["query"]),
        };

        parts.push(self.part(&query, input.query.as_ref())?);

        if let Some(headers) = &plan.headers {
            let part = RequestPart {
                field: "headers",
                declared: &operation.params.header,
                plan: headers,
                at: params_at.below(&["header"]),
            };

            parts.push(self.part(&part, input.headers.as_ref())?);
        }

        let body = match (&plan.body, &operation.input) {
            (Some(body), Some(declared)) => {
                Some(self.body(body, declared, &at.below(&["input"]))?)
            }
            (None, None) => None,
            (Some(_), None) | (None, Some(_)) => {
                return Err(InternalError::new(
                    "the plan of an operation does not follow the body it declares",
                ));
            }
        };
        let paging = self.paging(operation, &at);

        self.input_reader(&input.input, &parts, body.as_ref(), paging.as_ref());

        if let (Some(body), Some(declared)) = (&plan.body, &operation.input) {
            self.proof_readers(
                operation,
                body,
                declared,
                &at.below(&["input"]),
                &input.input,
            )?;
        }

        self.operation_function(function, &input.input);

        Ok(())
    }

    fn part(
        &mut self,
        part: &RequestPart<'run>,
        names: Option<&'run InputPartNames>,
    ) -> Result<PartRead<'run>, InternalError> {
        let field = part.field;
        let refuses_unknown = part.plan.unknown_keys == UnknownKeys::Refuse;
        let mut members = Vec::with_capacity(part.declared.len());

        for (index, (plan, param)) in part.plan.fields.iter().zip(part.declared).enumerate() {
            let place = part.at.at_index(index).below(&["type"]);

            members.push(Member {
                name: names
                    .and_then(|names| names.fields.get(&param.name))
                    .map(String::as_str),
                call: self.member_call(plan, &param.r#type, false, &place)?,
            });
        }

        let Some(names) = names else {
            return Ok(if refuses_unknown {
                PartRead::RefuseAll { field }
            } else {
                PartRead::CheckHeaders(members)
            });
        };

        self.impl_of(&names.type_name, |methods| {
            methods.block(FROM_REQUEST, |body| {
                body.line(&object_of(field));
                write_checks(body, &members);
                body.blank_line();

                if refuses_unknown {
                    write_unknown_refusal(body, &part.plan.fields);
                    body.blank_line();
                }

                write_conversion(body, &values_of(&members));
            });
        });

        Ok(PartRead::Typed {
            field,
            type_name: &names.type_name,
        })
    }

    /// Writes, for each path parameter a hook of `operation` is asked with, the function that reads it alone: a hook
    /// is asked before the rest of the request is validated.
    fn path_member_readers(
        &mut self,
        operation: &'run Operation,
        part: &RequestPart<'run>,
        names: &'run InputPartNames,
    ) -> Result<(), InternalError> {
        let asked = path_params_of_hooks(self.ir, operation);
        let mut readers = Vec::with_capacity(asked.len());

        for (index, (plan, param)) in part.plan.fields.iter().zip(part.declared).enumerate() {
            if !asked.contains(param.name.as_str()) {
                continue;
            }

            let Some(reader) = names.reader_of(&param.name) else {
                continue;
            };
            let place = part.at.at_index(index).below(&["type"]);
            let call = self.member_call(plan, &param.r#type, false, &place)?;
            let type_text = RustTypes::beside_schemas(self.ir, self.names).plain_type(
                &param.r#type,
                &place,
                self.refusals,
            );

            readers.push((reader, type_text, call));
        }

        if readers.is_empty() {
            return Ok(());
        }

        self.impl_of(&names.type_name, |methods| {
            for (index, (reader, type_text, call)) in readers.iter().enumerate() {
                if index > 0 {
                    methods.blank_line();
                }

                write_lone_reader(methods, reader, type_text, |body| {
                    body.line(&object_of("path"));
                    body.lines(&call.bound_to("let value =", STATEMENT_INDENT));
                });
            }
        });

        Ok(())
    }

    fn body(
        &mut self,
        plan: &BodyPlan,
        declared: &OperationInput,
        at: &IrLocation,
    ) -> Result<BodyRead<'run>, InternalError> {
        let proofs = declared.proofs.as_deref().unwrap_or_default();

        self.refuse_nullable_body_with_proofs(declared, at);

        let mut proof_checks = Vec::with_capacity(proofs.len());

        for (index, (field, proof)) in plan.proof_fields.iter().zip(proofs).enumerate() {
            let place = at.below_index("proofs", index).below(&["schema"]);

            proof_checks.push(Member {
                name: None,
                call: self.member_call(field, &proof.schema, false, &place)?,
            });
        }

        let schema_at = at.below(&["schema"]);
        let reader = self.reader(&plan.r#type, &declared.schema, false, &schema_at)?;

        Ok(BodyRead {
            call: ReaderCall {
                opening: "sent.read(".to_owned(),
                arguments: vec!["issues".to_owned()],
                reader: Box::new(reader),
            },
            proof_keys: keys_of(&plan.proof_fields),
            proof_checks,
        })
    }

    /// Writes, for each rule of `operation` with a proof, the function that reads the proof alone: the rule is asked
    /// before the body is validated.
    fn proof_readers(
        &mut self,
        operation: &'run Operation,
        plan: &BodyPlan,
        declared: &OperationInput,
        at: &IrLocation,
        type_name: &str,
    ) -> Result<(), InternalError> {
        let rules = rules_with_proofs(self.ir, operation);
        let proofs = declared.proofs.as_deref().unwrap_or_default();
        let mut readers = Vec::with_capacity(rules.len());

        for (rule, proof_name) in rules {
            let declared_proof = plan
                .proof_fields
                .iter()
                .zip(proofs)
                .enumerate()
                .find(|(_, (_, proof))| proof.name == proof_name);
            let (Some(hook), Some((index, (field, proof)))) =
                (self.names.hooks.rules.get(rule), declared_proof)
            else {
                continue;
            };
            let place = at.below_index("proofs", index).below(&["schema"]);
            let call = self.member_call(field, &proof.schema, false, &place)?;
            let plain_type = RustTypes::beside_schemas(self.ir, self.names).plain_type(
                &proof.schema,
                &place,
                self.refusals,
            );
            let type_text = if is_nullable(&proof.schema) {
                format!("Option<{plain_type}>")
            } else {
                plain_type
            };

            readers.push((hook.proof_reader(), type_text, call));
        }

        if readers.is_empty() {
            return Ok(());
        }

        self.impl_of(type_name, |methods| {
            for (index, (reader, type_text, call)) in readers.iter().enumerate() {
                if index > 0 {
                    methods.blank_line();
                }

                write_lone_reader(methods, reader, type_text, |body| {
                    body.blank_line();
                    body.line("let Ok(object) = InputValue::body(request).object(issues) else {");
                    body.indented(|refusal| refusal.line("return Err(found);"));
                    body.line("};");
                    body.blank_line();
                    body.lines(&call.bound_to("let value =", STATEMENT_INDENT));
                });
            }
        });

        Ok(())
    }

    /// The proofs are read from the members of the body: a `null` body would be accepted without them.
    fn refuse_nullable_body_with_proofs(&mut self, declared: &OperationInput, at: &IrLocation) {
        let has_proofs = declared
            .proofs
            .as_ref()
            .is_some_and(|proofs| !proofs.is_empty());

        if has_proofs && is_nullable(&declared.schema) {
            self.refusals
                .add_at_free_places(vec![refuse_not_generated_yet(
                    NotGeneratedForm::InputProofs,
                    "Proof fields beside a nullable body",
                    &at.below(&["proofs"]),
                )]);
        }
    }

    /// The paging of a list, whose refusals the route table gives too.
    fn paging(&mut self, operation: &Operation, at: &IrLocation) -> Option<PagingEntry> {
        let mut refusals = Vec::new();
        let paging = paging_entry(self.ir, operation, at, &mut refusals);

        self.refusals.add_at_free_places(refusals);

        paging
    }

    fn input_reader(
        &mut self,
        type_name: &str,
        parts: &[PartRead<'_>],
        body: Option<&BodyRead<'_>>,
        paging: Option<&PagingEntry>,
    ) {
        let header_checks = parts.iter().find_map(|part| match part {
            PartRead::CheckHeaders(checks) => Some(checks),
            PartRead::Typed { .. } | PartRead::RefuseAll { .. } => None,
        });
        let proof_checks = body
            .map(|body| &body.proof_checks)
            .filter(|checks| !checks.is_empty());

        self.impl_of(type_name, |methods| {
            methods.block(FROM_REQUEST, |statements| {
                write_input_reader(statements, parts, body, paging);
            });

            if let Some(checks) = header_checks {
                methods.blank_line();
                methods.block(CHECK_HEADERS, |statements| {
                    statements.line(&object_of("headers"));
                    write_checks(statements, checks);
                });
            }

            if let Some(checks) = proof_checks {
                methods.blank_line();
                methods.block(CHECK_PROOFS, |statements| write_checks(statements, checks));
            }
        });
    }

    fn operation_function(&mut self, function: &str, type_name: &str) {
        let opening = format!("pub(super) fn {function}(");
        let output = format!(") -> Result<operations::{type_name}, Issues>");
        let on_one_line = format!("{opening}{REQUEST_PARAMETER}{output}");
        let write_body = |body: &mut RustWriter| {
            body.line("let mut issues = Issues::new();");
            write_part_read(body, "input", type_name, "&mut issues");
            body.blank_line();
            body.line("issues.into_result(input)");
        };

        self.writer.blank_line();

        if on_one_line.chars().count() + " {".len() <= LINE_WIDTH {
            self.writer.block(&on_one_line, write_body);

            return;
        }

        self.writer.line(&opening);
        self.writer
            .indented(|signature| signature.line(&format!("{REQUEST_PARAMETER},")));
        self.writer.block(&output, write_body);
    }

    fn impl_of(&mut self, type_name: &str, methods: impl FnOnce(&mut RustWriter)) {
        self.writer.blank_line();
        self.writer
            .block(&format!("impl operations::{type_name}"), methods);
    }
}

/// Writes the function `name`, which reads one value of a request alone, of the type `type_text`: `read` binds `value`.
fn write_lone_reader(
    methods: &mut RustWriter,
    name: &str,
    type_text: &str,
    read: impl FnOnce(&mut RustWriter),
) {
    methods.signature(
        &format!("pub(super) fn {name}("),
        &[REQUEST_PARAMETER.to_owned()],
        &format!(") -> Result<{type_text}, Issues> {{"),
    );
    methods.indented(|body| {
        body.line("let mut found = Issues::new();");
        body.line("let issues = &mut found;");
        read(body);
        body.blank_line();
        body.line("found.into_result(value)");
    });
    methods.line("}");
}

/// The rules `operation` asks with a proof, each once, with the name of the proof.
fn rules_with_proofs<'run>(
    ir: &'run ContractIr,
    operation: &'run Operation,
) -> IndexMap<&'run str, &'run str> {
    operation
        .requires
        .iter()
        .filter_map(|requirement| {
            let Requirement::Rule(asked) = requirement else {
                return None;
            };
            let rule = asked.rule.as_str();
            let proof = ir.rules.get(rule)?.proof.as_ref()?;

            Some((rule, proof.name.as_str()))
        })
        .collect()
}

/// The path parameters the hooks of `operation` are asked with: the ids of its scopes, the subjects of its rights, those
/// on a member of the request included, and what the buckets of its rules count.
fn path_params_of_hooks<'run>(
    ir: &'run ContractIr,
    operation: &'run Operation,
) -> IndexSet<&'run str> {
    let subjects = operation.requires.iter().filter_map(|requirement| {
        let Requirement::Right(asked) = requirement else {
            return None;
        };

        asked.subject.as_ref().map(|subject| &subject.source)
    });
    let member_subjects = operation
        .field_rights
        .iter()
        .filter(|field_right| field_right.direction == Direction::Input)
        .filter_map(|field_right| field_right.subject.as_ref())
        .map(|subject| &subject.source);
    let counted = operation
        .requires
        .iter()
        .filter_map(|requirement| match requirement {
            Requirement::Rule(asked) => ir.buckets.get(asked.bucket.as_ref()?.as_str()),
            Requirement::Right(_) | Requirement::Unknown(_) => None,
        })
        .flat_map(|bucket| &bucket.key);

    operation
        .scopes
        .iter()
        .map(|scope| &scope.source)
        .chain(subjects)
        .chain(member_subjects)
        .chain(counted)
        .filter(|source| source.r#in == ValueSourceIn::Path)
        .filter_map(|source| source.name.as_deref())
        .collect()
}

/// Writes the statements that read the parts in the order of their issues: those of the two cursors come last.
fn write_input_reader(
    statements: &mut RustWriter,
    parts: &[PartRead<'_>],
    body: Option<&BodyRead<'_>>,
    paging: Option<&PagingEntry>,
) {
    let mut fields = Vec::with_capacity(parts.len() + 1);

    for part in parts {
        match part {
            PartRead::Typed { field, type_name } => {
                write_part_read(statements, field, type_name, "issues");
                fields.push(*field);
            }
            PartRead::RefuseAll { field } => {
                statements.line(&object_of(field));
                write_unknown_refusal(statements, &[]);
            }
            PartRead::CheckHeaders(_) => statements.line("Self::check_headers(request, issues);"),
        }

        statements.blank_line();
    }

    if let Some(body) = body {
        write_body_read(statements, body);
        statements.blank_line();
        fields.push("body");
    }

    if let Some(paging) = paging
        && let Some(before) = &paging.before_param
    {
        let arguments = [
            string_literal(&paging.position_param),
            string_literal(before),
            "issues".to_owned(),
        ];

        statements.line(&object_of("query"));
        statements.call("object.refuse_both_cursors(", &arguments, ");");
        statements.blank_line();
    }

    let values: Vec<(&str, String)> = fields
        .into_iter()
        .map(|field| (field, format!("{field}?")))
        .collect();

    write_conversion(statements, &values);
}

fn write_body_read(statements: &mut RustWriter, body: &BodyRead<'_>) {
    if body.proof_checks.is_empty() {
        statements.line("let sent = InputValue::body(request);");
    } else {
        statements.call_with_array(
            "let proofs = BodyProofs::new(",
            &body.proof_keys,
            "Self::check_proofs",
            ");",
        );
        statements.line("let sent = InputValue::body(request).with_proofs(&proofs);");
    }

    statements.lines(&body.call.bound_to("let body =", STATEMENT_INDENT));
}

/// Writes the statement that reads a type of the `operations` module into the variable `name`.
fn write_part_read(statements: &mut RustWriter, name: &str, type_name: &str, issues: &str) {
    let opening = format!("let {name} = operations::{type_name}::from_request(");
    let call = format!("operations::{type_name}::from_request(request, {issues})");

    if statements.fits(&format!("{INDENT}{call};")) {
        statements.binding(name, &call);

        return;
    }

    if statements.fits(&opening) {
        write_broken_call(statements, &opening, issues);

        return;
    }

    statements.line(&format!("let {name} ="));
    statements.indented(|below| {
        write_broken_call(
            below,
            &format!("operations::{type_name}::from_request("),
            issues,
        );
    });
}

fn write_broken_call(statements: &mut RustWriter, opening: &str, issues: &str) {
    statements.line(opening);
    statements.indented(|arguments| {
        if issues.len() <= SHORT_ARGUMENT_WIDTH {
            arguments.line(&format!("request, {issues},"));
        } else {
            arguments.line("request,");
            arguments.line(&format!("{issues},"));
        }
    });
    statements.line(");");
}

fn object_of(field: &str) -> String {
    format!("let object = InputObject::{field}(request);")
}
