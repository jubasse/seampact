//! The method that reads the input of an operation: the four parts of a request, all their issues at once.

use seampact_diagnostics::InternalError;
use seampact_ir::{Operation, OperationInput, Param};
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

impl ReadFunctions<'_> {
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
        let is_present = format!("if {SENT}, isPresent := x.RequiredBody(issues); isPresent");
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
            output.writer.block(&is_present, |found| {
                // A body that is no object is refused once, for its type.
                found.block(
                    &format!("if {OBJECT}, isObject := {SENT}.Object(); isObject"),
                    |checked| checked.line(statements.trim_end_matches('\n')),
                );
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
            .block(&format!("{is_present}{is_not_null}"), |found| {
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

/// The names of `fields` in the JSON, as Go literals.
pub(super) fn quoted_keys(fields: &[FieldPlan]) -> Vec<String> {
    fields
        .iter()
        .map(|field| string_literal(&field.key))
        .collect()
}
