//! The method `restrict`: what the caller may not see of a reply leaves it before it is sent.

use seampact_code_model::{access_identity, output_rights, principal_schema};
use seampact_ir::{ContractIr, Operation};

use crate::clone_functions::CloneFunctions;
use crate::go_file::GoImports;
use crate::go_framework::GoFramework;
use crate::go_writer::GoWriter;
use crate::hooks_module::HOOKS_INTERFACE;
use crate::operation_names::OperationNames;
use crate::steps_module::access_steps::RESTRICTED_BODY;
use crate::value_walk::VALUE;

/// The variable of the input the rights of the reply are asked with.
const ASKED: &str = "asked";

/// The variable that readies the context of each question asked of the reply.
pub(super) const REPLY_RIGHTS: &str = "rights";

/// Writes the method `restrict` of the input of `operation` from the `questions` of its rights; nothing without any.
pub(super) fn write_restrict_method(
    operation: &Operation,
    names: &OperationNames,
    framework: GoFramework<'_>,
    questions: &str,
    imports: &mut GoImports,
    writer: &mut GoWriter,
) {
    if output_rights(operation).next().is_none() {
        return;
    }

    imports.standard("context");
    writer.blank_line();
    writer.line(&format!(
        "// restrict removes from the reply of {} each member its caller has no right to. It follows the handler.",
        operation.id
    ));
    writer.block(
        &format!(
            "func ({VALUE} *{}) restrict(c {}, x *seampact.Exchange, hooks {HOOKS_INTERFACE}, reply seampact.Reply) error",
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
            method.line("// The client may be gone, but the handler has succeeded: its reply is still decided.");
            method.line(&format!(
                "{REPLY_RIGHTS} := x.ReplyRights(func(ctx context.Context) {{ {} }})",
                framework.set_context
            ));
            method.line(&format!("defer {REPLY_RIGHTS}.End()"));
            method.blank_line();
            method.line(questions.trim_matches('\n'));
            method.blank_line();
            method.line("return nil");
        },
    );
}

/// The input the rights of a reply are asked with.
pub(super) struct AskedInput {
    /// Its variable.
    pub(super) name: &'static str,
    /// The statements that make it before the handler runs; none for the variable `input` itself.
    pub(super) copies: String,
}

/// What the rights of the reply of `operation` are asked with: `input` itself when nothing the handler does with its own
/// copy reaches the caller there, none when no right is asked.
pub(super) fn asked_input<'run>(
    ir: &'run ContractIr,
    operation: &Operation,
    input: &'static str,
    clones: &mut CloneFunctions<'run>,
) -> Option<AskedInput> {
    output_rights(operation).next()?;

    let uncopied = AskedInput {
        name: input,
        copies: String::new(),
    };
    let access = access_identity(operation);
    let Some((access, schema)) =
        access.and_then(|access| Some((access, principal_schema(ir, access.identity)?)))
    else {
        return Some(uncopied);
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
        return Some(uncopied);
    }

    let mut body = GoWriter::new();

    body.line("// The handler may change what its input leads to: the rights of the reply are asked of the caller as it is now.");
    body.line(&format!("{ASKED} := {input}"));

    if access.optional {
        body.blank_line();
    }

    body.line(copies.trim_end());

    Some(AskedInput {
        name: ASKED,
        copies: body.finish(),
    })
}
