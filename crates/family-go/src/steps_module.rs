//! The file of the steps around the handler of each operation, in the check order of the contract: who calls, what the
//! hooks answer, the input, the app's own rules. The function that serves an operation runs them, then its handler.

mod access_steps;
mod cache_headers;
mod claim_steps;
mod input_steps;
mod params_literal;
mod restrict_method;
mod rule_steps;
mod serve_function;

pub use serve_function::serve_call;

use std::mem;

use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, Operation};
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

use crate::checks_module::ReadFunctions;
use crate::clone_functions::CloneFunctions;
use crate::go_file::{GoImports, go_file};
use crate::go_framework::GoFramework;
use crate::go_names::GoNames;
use crate::go_types::{GoTypes, RUNTIME_PACKAGE};
use crate::go_writer::GoWriter;
use crate::hooks_module::{HOOKS_INTERFACE, asked_fields};
use crate::operation_names::OperationNames;
use crate::operations_module::ServerPackage;
use crate::steps_module::access_steps::{AccessSteps, Moment, write_sent_member_functions};
use crate::steps_module::claim_steps::write_claim_method;
use crate::steps_module::input_steps::InputSteps;
use crate::steps_module::restrict_method::{asked_input, write_restrict_method};
use crate::steps_module::rule_steps::write_rules_method;
use crate::steps_module::serve_function::{INPUT, write_serve_function};
use crate::value_walk::VALUE;

/// The file `steps.go` of `package`: the method `access` of each operation's input, which tells who calls, then asks the
/// scopes, rights and rules of the operation, and keeps the caller and the scopes for the handler; the method `check`,
/// called after it, which reads the rest of the input, asks the rights of the restricted members it sends and compares the
/// values bound to the caller; then the method `claim` of an operation whose retries are safe; and, where the app may
/// set rules for the input, the method `applyRules`; and, where a member of the reply asks a right, the method `restrict`,
/// called once the handler answered. The function `serve<Operation>` calls them in this order, then the
/// handler.
///
/// It is written after the other files, once none of them refused a form: a contract with a refusal gets no step. The
/// functions its checks and its copies call are added to `reads` and `clones`, whose [`ReadFunctions::write_functions`]
/// and [`CloneFunctions::write_functions`] come later.
///
/// # Errors
///
/// [`InternalError`] when `names` or `reads` lacks what the contract holds.
pub fn steps_module<'run>(
    ir: &'run ContractIr,
    names: &'run GoNames,
    package: ServerPackage<'run>,
    framework: GoFramework<'_>,
    reads: &mut ReadFunctions<'run>,
    clones: &mut CloneFunctions<'run>,
    refusals: &mut Refusals,
) -> Result<String, InternalError> {
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();

    if !refusals.is_empty() {
        return Ok(go_file(package.name, &[], &imports, writer));
    }

    let asked = asked_fields(ir, names, package.schemas_path, refusals);

    imports.module(RUNTIME_PACKAGE);
    framework.context_package.add_to(&mut imports);

    for (index, operation) in ir.operations.iter().enumerate() {
        let id = &operation.id;
        let operation_names = names
            .operations
            .get(id.as_str())
            .ok_or_else(|| nameless("operation", id.as_str()))?;
        let mut steps = AccessSteps {
            ir,
            names,
            schemas_path: package.schemas_path,
            asked: &asked,
            index,
            operation,
            operation_names,
            at: IrLocation::operation_location(index, id.clone()),
            reads: &mut *reads,
            refusals: &mut *refusals,
            imports: &mut imports,
            body: GoWriter::new(),
            declared: Vec::new(),
            moment: Moment::Received,
        };

        steps.write()?;

        let body = mem::take(&mut steps.body).finish();

        write_access_method(operation, operation_names, framework, &body, &mut writer);

        InputSteps {
            ir,
            types: GoTypes::beside_schemas(ir, names, package.schemas_path),
            operation,
            operation_names,
            at: IrLocation::operation_location(index, id.clone()),
        }
        .write(steps.refusals, &mut steps.body)?;
        steps.restricted_members()?;
        steps.bindings()?;

        let body = mem::take(&mut steps.body).finish();

        write_check_method(operation, operation_names, framework, &body, &mut writer);

        write_claim_method(operation, operation_names, &mut writer);
        steps.replied_members()?;

        let questions = steps.body.finish();
        write_rules_method(
            operation,
            operation_names,
            clones,
            steps.imports,
            &mut writer,
        );

        write_restrict_method(
            operation,
            operation_names,
            framework,
            &questions,
            steps.imports,
            &mut writer,
        );

        let interface = names
            .endpoints_of(id.as_str())
            .ok_or_else(|| nameless("handler of the operation", id.as_str()))?;

        let asked = asked_input(ir, operation, INPUT, clones);

        write_serve_function(
            operation,
            operation_names,
            interface,
            framework,
            asked.as_ref(),
            steps.imports,
            &mut writer,
        );
    }

    write_sent_member_functions(&ir.operations, &mut imports, &mut writer);

    Ok(go_file(package.name, &[], &imports, writer))
}

/// Writes the method `access` of the input of `operation` from the statements `steps`.
fn write_access_method(
    operation: &Operation,
    names: &OperationNames,
    framework: GoFramework<'_>,
    steps: &str,
    writer: &mut GoWriter,
) {
    writer.blank_line();
    writer.line(&format!(
        "// access tells who calls {}, then asks its scopes, rights and rules in the order of the contract.",
        operation.id
    ));
    writer.block(
        &format!(
            "func ({VALUE} *{}) access(c {}, x *seampact.Exchange, hooks {HOOKS_INTERFACE}) error",
            names.input, framework.context_type
        ),
        |method| {
            // A public operation without a scope or a requirement asks nothing.
            if !steps.is_empty() {
                method.line(steps.trim_matches('\n'));
                method.blank_line();
            }

            method.line("return nil");
        },
    );
}

/// Writes the method `check` of the input of `operation` from the statements `steps`.
fn write_check_method(
    operation: &Operation,
    names: &OperationNames,
    framework: GoFramework<'_>,
    steps: &str,
    writer: &mut GoWriter,
) {
    writer.blank_line();
    writer.line(&format!(
        "// check reads the input of {} for its handler, or refuses the request with all its issues. It follows access.",
        operation.id
    ));
    writer.block(
        &format!(
            "func ({VALUE} *{}) check(c {}, x *seampact.Exchange, hooks {HOOKS_INTERFACE}) error",
            names.input, framework.context_type
        ),
        |method| {
            method.line(steps.trim_matches('\n'));
            method.blank_line();
            method.line("return nil");
        },
    );
}

/// The error of the declaration `id` of the `kind` given, which got no Go name although nothing was refused.
fn nameless(kind: &str, id: &str) -> InternalError {
    InternalError::new(format!("the {kind} '{id}' has no Go name"))
}
