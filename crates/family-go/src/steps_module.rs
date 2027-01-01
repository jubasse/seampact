//! The file of the steps around the handler of each operation, in the check order of the contract: who calls, what the
//! hooks answer, the input, the app's own rules.

mod access_steps;
mod input_steps;
mod params_literal;
mod rule_steps;

use std::mem;

use seampact_diagnostics::InternalError;
use seampact_ir::ContractIr;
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
use crate::operation_names::INPUT_RULES_TYPE;
use crate::operations_module::ServerPackage;
use crate::steps_module::access_steps::{AccessSteps, Moment, write_sent_member_functions};
use crate::steps_module::input_steps::InputSteps;
use crate::steps_module::rule_steps::{RULES, write_rule_steps};
use crate::value_walk::VALUE;

/// The file `steps.go` of `package`: the method `access` of each operation's input, which tells who calls, then asks the
/// scopes, rights and rules of the operation, and keeps the caller and the scopes for the handler; and the method
/// `check`, called after it, which reads the rest of the input, asks the rights of the restricted members it sends,
/// compares the values bound to the caller, then asks the app's own rules.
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

        writer.blank_line();
        writer.line(&format!(
            "// access tells who calls {id}, then asks its scopes, rights and rules in the order of the contract."
        ));
        writer.block(
            &format!(
                "func ({VALUE} *{}) access(c {}, x *seampact.Exchange, hooks {HOOKS_INTERFACE}) error",
                operation_names.input, framework.context_type
            ),
            |method| {
                // A public operation without a scope or a requirement asks nothing.
                if !body.is_empty() {
                    method.line(body.trim_matches('\n'));
                    method.blank_line();
                }

                method.line("return nil");
            },
        );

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
        write_rule_steps(
            operation,
            operation_names,
            clones,
            steps.imports,
            &mut steps.body,
        );

        let body = steps.body.finish();

        writer.blank_line();
        writer.line(&format!(
            "// check reads the input of {id} for its handler, or refuses the request with all its issues. It follows access."
        ));
        writer.block(
            &format!(
                "func ({VALUE} *{}) check(c {}, x *seampact.Exchange, hooks {HOOKS_INTERFACE}, {RULES} {INPUT_RULES_TYPE}) error",
                operation_names.input, framework.context_type
            ),
            |method| {
                method.line(body.trim_matches('\n'));
                method.blank_line();
                method.line("return nil");
            },
        );
    }

    write_sent_member_functions(&ir.operations, &mut imports, &mut writer);

    Ok(go_file(package.name, &[], &imports, writer))
}

/// The error of the declaration `id` of the `kind` given, which got no Go name although nothing was refused.
fn nameless(kind: &str, id: &str) -> InternalError {
    InternalError::new(format!("the {kind} '{id}' has no Go name"))
}
