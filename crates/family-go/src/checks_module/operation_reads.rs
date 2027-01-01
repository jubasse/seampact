//! The method that reads the input of an operation: the four parts of a request, all their issues at once.

use seampact_diagnostics::InternalError;
use seampact_ir::{Operation, OperationInput, Param};
use seampact_plan::paging::paging_entry;
use seampact_plan::server_forms::Refusals;
use seampact_plan::validators::{BodyPlan, FieldPlan, ObjectPlan, OperationInputPlan, UnknownKeys};
use seampact_target::IrLocation;

use crate::checks_module::{
    NOT_KEPT, OBJECT, Output, ReadFunctions, SchemaReads, Sent, unknown_refusal, unlike_its_schema,
    without_null,
};
use crate::go_file::GoImports;
use crate::go_literal::string_literal;
use crate::go_types::{RUNTIME_PACKAGE, Shape};
use crate::go_writer::GoWriter;
use crate::operation_names::{MemberNames, OperationNames};
use crate::value_walk::{Place, VALUE, WalkedMember};

/// The variable of a body as it was sent.
const SENT: &str = "sent";
const IS_BODY_PRESENT: &str = "if sent, isPresent := x.RequiredBody(issues); isPresent";

/// A part of a request beside its body.
struct ReadPart<'plan, 'run> {
    /// The variable that holds it as it was sent.
    variable: &'static str,
    /// The field of the input that keeps it, which is also the method of the exchange that opens it.
    field: &'static str,
    plan: Option<&'plan ObjectPlan>,
    params: &'run [Param],
    names: Option<&'run MemberNames>,
    at: IrLocation,
}

/// A member of a request that is checked before the others, for a hook to read.
#[derive(Debug, Clone, Copy)]
pub(crate) enum EarlyMember<'text> {
    /// The path parameter of this name.
    Path(&'text str),
    /// The proof of this name, a member of the body.
    Proof(&'text str),
}

/// The type a variable needs to hold a checked member, and the statements that check it.
#[derive(Debug)]
pub(crate) struct EarlyCheck {
    pub(crate) type_text: String,
    pub(crate) statements: String,
}

impl ReadFunctions<'_> {
    /// The check of `member` alone, one of the operation at `index` in the contract, whose converted value goes to
    /// `variable` and whose issues go to the variable `issues`, a pointer.
    ///
    /// The functions it calls are written by [`Self::write_functions`], in the same package.
    ///
    /// # Errors
    ///
    /// [`InternalError`] when the operation has no such member.
    pub(crate) fn early_check(
        &mut self,
        index: usize,
        member: EarlyMember<'_>,
        variable: &str,
        imports: &mut GoImports,
        refusals: &mut Refusals,
    ) -> Result<EarlyCheck, InternalError> {
        let ir = self.requests.walk.ir;
        let operation = ir.operations.get(index).ok_or_else(unlike_its_schema)?;
        let plan = self.operations.get(index).ok_or_else(unlike_its_schema)?;
        let at = IrLocation::operation_location(index, operation.id.clone());
        let (object, field, name, type_use, at) = match member {
            EarlyMember::Path(name) => {
                let fields = plan.path.iter().flat_map(|path| &path.fields);
                let (position, (field, param)) = fields
                    .zip(&operation.params.path)
                    .enumerate()
                    .find(|(_, (_, param))| param.name == name)
                    .ok_or_else(unlike_its_schema)?;
                let at = at.below(&["params"]).below_index("path", position);

                (
                    "x.Path(issues)",
                    field,
                    &param.name,
                    &param.r#type,
                    at.below(&["type"]),
                )
            }
            EarlyMember::Proof(name) => {
                let fields = plan.body.iter().flat_map(|body| &body.proof_fields);
                let proofs = operation.input.iter().flat_map(|input| &input.proofs);
                let (position, (field, proof)) = fields
                    .zip(proofs.flatten())
                    .enumerate()
                    .find(|(_, (_, proof))| proof.name == name)
                    .ok_or_else(unlike_its_schema)?;
                let at = at.below(&["input"]).below_index("proofs", position);

                (
                    OBJECT,
                    field,
                    &proof.name,
                    &proof.schema,
                    at.below(&["schema"]),
                )
            }
        };
        let types = self.requests.types;
        let type_text = types.type_text(type_use, &at, imports, refusals);
        let walked = WalkedMember {
            name,
            place: Place::new(variable),
            shape: types.item_shape(type_use),
            type_use,
        };
        let mut check = GoWriter::new();
        let mut output = Output {
            imports,
            refusals,
            rules: &mut self.rules,
            writer: &mut check,
        };

        self.requests
            .member(object, field, &walked, &at, &mut output)?;

        let mut writer = GoWriter::new();

        match member {
            EarlyMember::Path(_) => writer.line(check.finish().trim_matches('\n')),
            EarlyMember::Proof(_) => {
                writer.block(IS_BODY_PRESENT, |found| {
                    write_object_check(found, &check.finish());
                });
            }
        }

        Ok(EarlyCheck {
            type_text,
            statements: writer.finish().trim_matches('\n').to_owned(),
        })
    }

    /// Writes the method `read` of the input of each operation, which checks the request and keeps what it holds.
    ///
    /// The functions it calls are written by [`Self::write_functions`], in the same package.
    ///
    /// # Errors
    ///
    /// [`InternalError`] when a plan does not follow its operation.
    pub fn write_input_methods(
        &mut self,
        imports: &mut GoImports,
        refusals: &mut Refusals,
        writer: &mut GoWriter,
    ) -> Result<(), InternalError> {
        let ir = self.requests.walk.ir;
        let names = self.requests.walk.names;

        for (index, (operation, plan)) in ir.operations.iter().zip(&self.operations).enumerate() {
            // A name `GoNames` lacks was refused there.
            let Some(operation_names) = names.operations.get(operation.id.as_str()) else {
                continue;
            };
            let at = IrLocation::operation_location(index, operation.id.clone());
            let mut body = GoWriter::new();
            let mut inside = Output {
                imports: &mut *imports,
                refusals: &mut *refusals,
                rules: &mut self.rules,
                writer: &mut body,
            };

            self.requests
                .input(operation, plan, operation_names, &at, &mut inside)?;
            self.requests
                .both_cursors(operation, &at, inside.refusals, inside.writer);

            let body = body.finish();
            let input = &operation_names.input;

            imports.module(RUNTIME_PACKAGE);
            writer.blank_line();
            writer.line(&format!(
                "// read checks a request of {} and converts it, all its issues at once.",
                operation.id
            ));
            writer.block(
                &format!(
                    "func ({VALUE} *{input}) read(x *seampact.Exchange, issues *seampact.Issues)"
                ),
                |method| method.line(body.trim_matches('\n')),
            );
        }

        Ok(())
    }
}

impl<'run> SchemaReads<'run> {
    fn input(
        &mut self,
        operation: &'run Operation,
        plan: &OperationInputPlan,
        names: &'run OperationNames,
        at: &IrLocation,
        output: &mut Output<'_>,
    ) -> Result<(), InternalError> {
        let params = &operation.params;
        let params_at = at.below(&["params"]);
        let parts = [
            ReadPart {
                variable: "path",
                field: "Path",
                plan: plan.path.as_ref(),
                params: &params.path,
                names: names.path.as_ref(),
                at: params_at.below(&["path"]),
            },
            ReadPart {
                variable: "query",
                field: "Query",
                plan: Some(&plan.query),
                params: &params.query,
                names: names.query.as_ref(),
                at: params_at.below(&["query"]),
            },
            ReadPart {
                variable: "headers",
                field: "Headers",
                plan: plan.headers.as_ref(),
                params: &params.header,
                names: names.headers.as_ref(),
                at: params_at.below(&["header"]),
            },
        ];

        for part in &parts {
            if let Some(plan) = part.plan {
                self.params(part, plan, output)?;
            }
        }

        if let (Some(input), Some(plan)) = (&operation.input, &plan.body) {
            self.body(input, plan, &at.below(&["input"]), output)?;
        }

        Ok(())
    }

    /// Refuses the two cursors of a list sent at once, after every other issue of the request.
    fn both_cursors(
        &self,
        operation: &Operation,
        at: &IrLocation,
        refusals: &mut Refusals,
        writer: &mut GoWriter,
    ) {
        let mut found = Vec::new();
        let paging = paging_entry(self.walk.ir, operation, at, &mut found);

        refusals.add_at_free_places(found);

        let Some(paging) = paging else { return };
        let Some(before) = &paging.before_param else {
            return;
        };

        writer.blank_line();
        writer.line(&format!(
            "x.Query(issues).RefuseBothCursors({}, {})",
            string_literal(&paging.position_param),
            string_literal(before)
        ));
    }

    fn params(
        &mut self,
        part: &ReadPart<'_, 'run>,
        plan: &ObjectPlan,
        output: &mut Output<'_>,
    ) -> Result<(), InternalError> {
        let variable = part.variable;
        let refuses_unknown = plan.unknown_keys == UnknownKeys::Refuse;

        output.writer.blank_line();

        if plan.fields.is_empty() {
            // The query of an operation without parameters.
            if refuses_unknown {
                output
                    .writer
                    .line(&format!("x.{}(issues).RefuseUnknown()", part.field));
            }

            return Ok(());
        }

        output
            .writer
            .line(&format!("{variable} := x.{}(issues)", part.field));

        for (index, (field, param)) in plan.fields.iter().zip(part.params).enumerate() {
            // The caller's credentials are checked, and are no field of the input.
            let kept = part.names.and_then(|names| names.fields.get(&param.name));
            let (target, shape) = kept.map_or((NOT_KEPT.to_owned(), Shape::Value), |kept| {
                (
                    format!("{VALUE}.{}.{kept}", part.field),
                    self.types.param_shape(param),
                )
            });
            let member = WalkedMember {
                name: &param.name,
                place: Place::new(&target),
                shape,
                type_use: &param.r#type,
            };

            output.writer.blank_line();
            self.member(
                variable,
                field,
                &member,
                &part.at.at_index(index).below(&["type"]),
                output,
            )?;
        }

        if refuses_unknown {
            let known = quoted_keys(&plan.fields);

            output.writer.blank_line();
            output
                .writer
                .line(&unknown_refusal(variable, &known, false));
        }

        Ok(())
    }

    fn body(
        &mut self,
        input: &'run OperationInput,
        plan: &BodyPlan,
        at: &IrLocation,
        output: &mut Output<'_>,
    ) -> Result<(), InternalError> {
        let mut block = GoWriter::new();
        let mut inside = Output {
            imports: &mut *output.imports,
            refusals: &mut *output.refusals,
            rules: &mut *output.rules,
            writer: &mut block,
        };

        if !plan.proof_fields.is_empty() {
            self.body_with_proofs(input, plan, at, &mut inside)?;

            let statements = block.finish();

            output.writer.blank_line();
            output.writer.block(IS_BODY_PRESENT, |found| {
                write_object_check(found, &statements);
            });

            return Ok(());
        }

        let (sent_plan, allows_null) = without_null(&plan.r#type);
        let sent = Sent {
            plan: sent_plan,
            type_use: &input.schema,
            cursor: SENT,
            depth: 0,
        };
        let shape = self.types.item_shape(&input.schema);

        self.assign(
            &format!("{VALUE}.Body"),
            shape,
            sent,
            &at.below(&["schema"]),
            &mut inside,
        )?;

        let assignment = block.finish();
        let is_not_null = if allows_null {
            format!(" && !{SENT}.IsNull()")
        } else {
            String::new()
        };

        output.writer.blank_line();
        output
            .writer
            .block(&format!("{IS_BODY_PRESENT}{is_not_null}"), |found| {
                found.line(assignment.trim_end_matches('\n'));
            });

        Ok(())
    }

    /// Writes the checks of a body and of the proofs sent as its members, which no type of the package holds.
    fn body_with_proofs(
        &mut self,
        input: &'run OperationInput,
        plan: &BodyPlan,
        at: &IrLocation,
        output: &mut Output<'_>,
    ) -> Result<(), InternalError> {
        let walked = self.declared(&input.schema)?;
        let read = self.walk.function(walked);
        let proofs = input.proofs.as_deref().unwrap_or_default();

        output
            .writer
            .line(&format!("body, refuseUnknown := {SENT}.HoldUnknown()"));
        output.writer.line(&format!(
            "{VALUE}.Body = {read}(body, {})",
            quoted_keys(&plan.proof_fields).join(", ")
        ));

        if proofs.len() != plan.proof_fields.len() {
            return Err(unlike_its_schema());
        }

        for (index, (field, proof)) in plan.proof_fields.iter().zip(proofs).enumerate() {
            let member = WalkedMember {
                name: &proof.name,
                place: Place::new(NOT_KEPT),
                shape: Shape::Value,
                type_use: &proof.schema,
            };

            output.writer.blank_line();
            self.member(
                OBJECT,
                field,
                &member,
                &at.below_index("proofs", index).below(&["schema"]),
                output,
            )?;
        }

        output.writer.blank_line();
        output.writer.line("refuseUnknown()");

        Ok(())
    }
}

/// Writes `statements`, which read the members of a body; one that is no object is refused once, for its type.
fn write_object_check(found: &mut GoWriter, statements: &str) {
    found.block(
        &format!("if {OBJECT}, isObject := {SENT}.Object(); isObject"),
        |checked| checked.line(statements.trim_matches('\n')),
    );
}

/// The names of `fields` in the JSON, as Go literals.
pub(super) fn quoted_keys(fields: &[FieldPlan]) -> Vec<String> {
    fields
        .iter()
        .map(|field| string_literal(&field.key))
        .collect()
}
