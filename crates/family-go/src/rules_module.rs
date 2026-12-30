//! The file of the rules an app adds to the inputs: a struct per operation, with a function per part of its request.

use seampact_ir::ContractIr;
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

use crate::go_file::{GoImports, go_file};
use crate::go_names::GoNames;
use crate::go_types::{GoTypes, RUNTIME_PACKAGE};
use crate::go_writer::{GoField, GoWriter};
use crate::operation_names::{INPUT_RULES_TYPE, OperationNames};
use crate::operations_module::ServerPackage;

/// The file `rules.go` of `package`, in the order of the contract's operations.
///
/// A part an operation lacks has no field, so a rule on it does not compile. A relay has no struct.
#[must_use]
pub fn rules_module(
    ir: &ContractIr,
    names: &GoNames,
    package: ServerPackage<'_>,
    refusals: &mut Refusals,
) -> String {
    let types = GoTypes::beside_schemas(ir, names, package.schemas_path);
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();
    let mut operations = Vec::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        // A name `GoNames` lacks was refused there.
        let Some(operation_names) = names.operations.get(operation.id.as_str()) else {
            continue;
        };
        let Some(rules) = &operation_names.input_rules else {
            continue;
        };
        let at = IrLocation::operation_location(index, operation.id.clone());
        let body = operation.input.as_ref().map(|input| {
            let body_at = at.below(&["input", "schema"]);

            types.type_text(&input.schema, &body_at, &mut imports, refusals)
        });
        let parts = rule_fields(operation_names, body.as_deref());

        writer.blank_line();
        writer.line(&format!(
            "// {rules} are the app's own rules of {}, none for a part left nil.",
            operation.id
        ));
        writer.structure(rules, &parts);
        imports.standard("context");
        imports.module(RUNTIME_PACKAGE);
        operations.push(field(&operation_names.method, rules.clone()));
    }

    writer.blank_line();
    writer.line(&format!(
        "// {INPUT_RULES_TYPE} are the app's own rules of the api {}, by operation.",
        ir.api.id.as_str()
    ));
    writer.structure(INPUT_RULES_TYPE, &operations);

    go_file(package.name, &[], &imports, writer)
}

/// The function of each part of an operation's request, `body` the type of the body of one that has a body.
fn rule_fields(names: &OperationNames, body: Option<&str>) -> Vec<GoField> {
    let parts = [
        ("Path", "path", names.path.as_ref()),
        ("Query", "query", names.query.as_ref()),
        ("Headers", "headers", names.headers.as_ref()),
    ];

    parts
        .into_iter()
        .filter_map(|(name, argument, members)| Some((name, argument, members?.type_name.as_str())))
        .chain(body.map(|type_text| ("Body", "body", type_text)))
        .map(|(name, argument, type_text)| {
            let function = format!(
                "func(ctx context.Context, {argument} {type_text}) ([]seampact.Violation, error)"
            );

            field(name, function)
        })
        .collect()
}

fn field(name: &str, type_text: String) -> GoField {
    GoField {
        comment: Vec::new(),
        name: Some(name.to_owned()),
        type_text,
        tag: None,
    }
}
