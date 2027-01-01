//! The method `restrict`: what the caller may not see of a reply leaves it before it is sent.

use seampact_code_model::{access_identity, principal_schema};
use seampact_ir::{ContractIr, Operation};

use crate::clone_functions::CloneFunctions;
use crate::go_framework::GoFramework;
use crate::go_writer::GoWriter;
use crate::hooks_module::HOOKS_INTERFACE;
use crate::operation_names::OperationNames;
use crate::operations_module::output_rights;
use crate::steps_module::access_steps::RESTRICTED_BODY;
use crate::value_walk::VALUE;

/// The variable of the input the rights of the reply are asked with.
const ASKED: &str = "asked";

/// Writes the method `restrict` of the input of `operation` from the `questions` of its rights; nothing without any.
pub(super) fn write_restrict_method(
    operation: &Operation,
    names: &OperationNames,
    framework: GoFramework<'_>,
    questions: &str,
    writer: &mut GoWriter,
) {
    if output_rights(operation).next().is_none() {
        return;
    }

    writer.blank_line();
    writer.line(&format!(
        "// restrict removes from the reply of {} each member its caller has no right to. It follows the handler.",
        operation.id
    ));
    writer.block(
        &format!(
            "func ({VALUE} *{}) restrict(c {}, hooks {HOOKS_INTERFACE}, reply seampact.Reply) error",
            names.input, framework.context_type
        ),
        |method| {
            method.line(&format!(
                "{RESTRICTED_BODY}, isRestricted := reply.Body.(*seampact.RestrictedBody)"
            ));
            method.block("if !isRestricted", |other| {
                other.line("// The body of this status has no such member.");
                other.line("return nil");
            });
            method.blank_line();
            method.line(questions.trim_matches('\n'));
            method.blank_line();
            method.line("return nil");
        },
    );
}

/// Writes the copy of `input` the rights of the reply are asked with, and answers its variable: `input` itself when
/// nothing the handler does with its own copy reaches the caller there, none when no right is asked.
pub(super) fn write_asked_input<'run>(
    ir: &'run ContractIr,
    operation: &Operation,
    input: &'static str,
    clones: &mut CloneFunctions<'run>,
    body: &mut GoWriter,
) -> Option<&'static str> {
    output_rights(operation).next()?;

    let access = access_identity(operation);
    let Some((access, schema)) =
        access.and_then(|access| Some((access, principal_schema(ir, access.identity)?)))
    else {
        return Some(input);
    };
    let mut copies = GoWriter::new();

    clones.copy_schema(
        &format!("{ASKED}.Principal"),
        access.optional,
        schema,
        &mut copies,
    );

    let copies = copies.finish();

    if copies.is_empty() {
        return Some(input);
    }

    body.line("// The handler may change what its input leads to: the rights of the reply are asked of the caller as it is now.");
    body.line(&format!("{ASKED} := {input}"));

    if access.optional {
        body.blank_line();
    }

    body.line(copies.trim_end());
    body.blank_line();

    Some(ASKED)
}
