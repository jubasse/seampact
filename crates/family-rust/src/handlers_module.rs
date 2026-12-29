//! The `handlers` module: a trait per resource, with the method the app writes for each of its operations.

use seampact_ir::{ContractIr, Operation};

use crate::access_types::{AccessTypes, scope_ids};
use crate::doc_comment::declaration_comment;
use crate::rust_names::{EndpointsNames, RustNames};
use crate::rust_writer::RustWriter;

/// `Future` is imported for an app whose edition has it in no prelude.
const IMPORTS: &str = "\
use ::std::future::Future;

use super::operations;";

/// The text of the `handlers` module of `ir`: a trait per resource, or per surface for what belongs to none.
///
/// A form this library does not write is refused where the `operations` module writes its types.
#[must_use]
pub fn handlers_module(ir: &ContractIr, names: &RustNames) -> String {
    let access = AccessTypes::new(ir, names);
    let mut writer = RustWriter::new();

    writer.lines(&IMPORTS.lines().map(str::to_owned).collect::<Vec<_>>());

    for endpoints in &names.endpoints {
        let operations: Vec<&Operation> = ir
            .operations
            .iter()
            .filter(|operation| endpoints.operations.contains(operation.id.as_str()))
            .collect();

        endpoints_trait(&mut writer, endpoints, &operations, names, access);
    }

    writer.finish()
}

fn endpoints_trait(
    writer: &mut RustWriter,
    endpoints: &EndpointsNames,
    operations: &[&Operation],
    names: &RustNames,
    access: AccessTypes<'_>,
) {
    let resolved: Vec<Vec<&str>> = operations
        .iter()
        .map(|operation| scope_ids(operation))
        .collect();

    writer.blank_line();
    writer.line(&format!(
        "/// The handlers of `{}`, which the boundary calls once it has accepted a request.",
        endpoints.owner
    ));
    writer.block(
        &format!("pub trait {}: Send + Sync + 'static", endpoints.trait_name),
        |body| {
            for (id, value) in &names.hooks.scope_values {
                if !resolved.iter().flatten().any(|scope_id| scope_id == id) {
                    continue;
                }

                let type_name = &value.type_name;

                body.line(&format!("/// The app's value of the scope `{id}`."));
                body.line(&format!("type {type_name}: Send + Sync + 'static;"));
                body.blank_line();
            }

            for (index, operation) in operations.iter().enumerate() {
                if index > 0 {
                    body.blank_line();
                }

                handler_method(body, operation, names, access);
            }
        },
    );
}

fn handler_method(
    body: &mut RustWriter,
    operation: &Operation,
    names: &RustNames,
    access: AccessTypes<'_>,
) {
    let id = operation.id.as_str();
    // A name `RustNames` lacks was refused there.
    let (Some(function), Some(input), Some(outcome)) = (
        names.operation_functions.get(id),
        names.operation_inputs.get(id),
        names.operation_outcomes.get(id),
    ) else {
        return;
    };
    let scope_values: Vec<String> = access
        .scopes(&[scope_ids(operation)])
        .iter()
        .map(|scope| format!("Self::{}", scope.names.type_name))
        .collect();
    let docs = declaration_comment(&operation.docs, operation.deprecated.as_ref().map(|_| true));

    body.line(&format!("/// Answers `{id}`."));

    if !docs.is_empty() {
        body.line("///");
        body.lines(&docs);
    }

    body.line(&format!("fn {function}("));
    body.indented(|parameters| {
        let context = format!("context: operations::{}", outcome.context);

        parameters.line("&self,");

        if scope_values.is_empty() {
            parameters.line(&format!("{context},"));
        } else {
            parameters.type_arguments(&format!("{context}<"), &scope_values, ">,");
        }

        parameters.line(&format!("input: operations::{},", input.input));
    });
    body.future_answer(
        "Result",
        &[
            format!("operations::{}", outcome.result),
            format!("operations::{}", outcome.errors),
        ],
    );
}
