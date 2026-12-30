//! The file of the interfaces the app implements: one per resource, with a method per operation, all embedded in one.

use seampact_ir::{ContractIr, Operation};

use crate::doc_comment::declaration_comment;
use crate::go_file::{GoImports, go_file};
use crate::go_names::GoNames;
use crate::go_writer::GoWriter;
use crate::operation_names::OperationNames;
use crate::operations_module::ServerPackage;

/// The interface that embeds those of the resources.
pub(crate) const HANDLERS_INTERFACE: &str = "Handlers";

/// The file `handlers.go` of `package`: the interfaces in the order of their names, as `Handlers` embeds them, and the
/// methods of each in the order of the contract's operations.
#[must_use]
pub fn handlers_module(ir: &ContractIr, names: &GoNames, package: ServerPackage<'_>) -> String {
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();
    let mut interfaces: Vec<&str> = names.endpoints.keys().map(String::as_str).collect();

    interfaces.sort_unstable();

    for interface in &interfaces {
        writer.blank_line();
        writer.line(&format!(
            "// {interface} is a part of {HANDLERS_INTERFACE}, which an app may implement in a struct of its own."
        ));
        writer.block(&format!("type {interface} interface"), |body| {
            for (operation, operation_names) in operations_of(ir, names, interface) {
                write_handler(body, operation, operation_names);
            }
        });
        imports.standard("context");
    }

    writer.blank_line();
    writer.line(&format!(
        "// {HANDLERS_INTERFACE} holds the handler of every operation of the api {}.",
        ir.api.id.as_str()
    ));
    writer.block(&format!("type {HANDLERS_INTERFACE} interface"), |body| {
        for interface in &interfaces {
            body.line(interface);
        }
    });

    go_file(package.name, &[], &imports, writer)
}

/// The operations whose handlers `interface` holds.
fn operations_of<'run>(
    ir: &'run ContractIr,
    names: &'run GoNames,
    interface: &str,
) -> impl Iterator<Item = (&'run Operation, &'run OperationNames)> {
    let held = names.endpoints.get(interface);

    ir.operations.iter().filter_map(move |operation| {
        let id = operation.id.as_str();
        let is_held = held.is_some_and(|ids| ids.iter().any(|held_id| held_id == id));

        // A name `GoNames` lacks was refused there.
        names
            .operations
            .get(id)
            .filter(|_| is_held)
            .map(|operation_names| (operation, operation_names))
    })
}

fn write_handler(body: &mut GoWriter, operation: &Operation, names: &OperationNames) {
    let method = &names.method;
    let sentence = format!("{method} is the handler of {}.", operation.id);
    let deprecated = operation.deprecated.is_some();

    body.blank_line();
    body.lines(&declaration_comment(
        &sentence,
        &operation.docs,
        Some(deprecated),
    ));
    body.line(&format!(
        "{method}(ctx context.Context, in {}) ({}, error)",
        names.input, names.result
    ));
}
