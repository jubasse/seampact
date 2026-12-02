//! The handlers module: one interface per resource, each method taking the operation's input with
//! the caller's read-only `principal` and `scopes`.

use indexmap::IndexMap;
use seampact_family_typescript::{ExportNames, string_literal};
use seampact_ir::ContractIr;
use seampact_target::{
    ImportSpecifierStyle, IrLocation, Link, Refusal, TargetFailure, refuse_inconsistent_ir,
};

use crate::link_descriptors::types_descriptor_of;
use crate::refusal_code;
use crate::server_types::{
    HANDLER_INPUTS_EXPORT, HOOKS_PACKAGE, OPERATION_ACCESS_EXPORT, handler_access_type,
    handler_interface_name, import_line, operation_identifier,
};
use crate::type_imports::TypeImports;

const DECORATED_PARAMETERS: &str = ", ...decorated: unknown[]";
const HANDLER_INTERFACE_DOC: &str =
    "/** The handlers a controller implements; each returns a declared success or error. */";

/// What a handler method takes: its input alone, or its input then the arguments the app's param
/// decorators give (`NestJS`), which a method compares bivariantly, so a method may declare them
/// with their own types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandlerParameters {
    /// The input alone.
    InputOnly,
    /// The input, then the decorated arguments.
    InputThenDecorated,
}

/// The handlers module of the api at `from_file`, typed from the types link `types`.
///
/// An operation the types link has no types for, and a name two members export, are pushed on
/// `refusals`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the naming rules cannot derive, or a `types` link that
/// holds another kind of descriptor.
pub fn handlers_source(
    ir: &ContractIr,
    types: &Link,
    from_file: &str,
    parameters: HandlerParameters,
    refusals: &mut Vec<Refusal>,
    style: ImportSpecifierStyle,
) -> Result<String, TargetFailure> {
    let descriptor = types_descriptor_of(types)?;
    let trailing = match parameters {
        HandlerParameters::InputThenDecorated => DECORATED_PARAMETERS,
        HandlerParameters::InputOnly => "",
    };
    let mut imports = TypeImports::new(types, from_file, style);
    let mut groups: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut access_members: Vec<String> = Vec::new();
    let mut input_members: Vec<String> = Vec::new();
    let mut names = ExportNames::new(from_file);

    names.claim(
        OPERATION_ACCESS_EXPORT,
        &member_only("the generated access map"),
        refusals,
    );
    names.claim(
        HANDLER_INPUTS_EXPORT,
        &member_only("the generated handler input map"),
        refusals,
    );

    for (index, operation) in ir.operations.iter().enumerate() {
        let location = IrLocation::operation_location(index, operation.id.clone());
        let Some(exports) = descriptor.operations.get(operation.id.as_str()) else {
            refusals.push(refuse_inconsistent_ir(
                refusal_code::LINK_TYPES_OPERATION_MISSING,
                "The types link has no types for this operation",
                &location,
            ));

            continue;
        };

        let group = handler_interface_name(ir, operation)?;
        let members = groups.entry(group.clone()).or_default();

        if members.is_empty() {
            names.claim(&group, &location.below(&["resource"]), refusals);
        }

        let method = operation_identifier(operation)?;
        let access_key = string_literal(&method);
        let access_type = handler_access_type(ir, operation, descriptor, &mut imports);

        access_members.push(format!("  readonly {access_key}: {access_type};"));
        input_members.push(format!(
            "  readonly {access_key}: {} & {OPERATION_ACCESS_EXPORT}[{access_key}];",
            imports.reference(&exports.input)
        ));
        members.push(format!(
            "  {method}(input: {HANDLER_INPUTS_EXPORT}[{access_key}]{trailing}): Awaitable<{} | {}>;",
            imports.reference(&exports.output),
            imports.reference(&exports.errors)
        ));
    }

    let interfaces: Vec<String> = groups
        .iter()
        .map(|(group, members)| {
            format!(
                "{HANDLER_INTERFACE_DOC}\nexport interface {group} {{\n{}\n}}",
                members.join("\n")
            )
        })
        .collect();
    let body = [
        "/** What each operation's handler reads of its caller: the principal (null when anonymous) and the resolved scopes. */".to_owned(),
        format!("export type {OPERATION_ACCESS_EXPORT} = {{\n{}\n}};", access_members.join("\n")),
        String::new(),
        "/** The input each operation's handler receives: the validated input with its caller's read-only members. */".to_owned(),
        format!("export type {HANDLER_INPUTS_EXPORT} = {{\n{}\n}};", input_members.join("\n")),
        String::new(),
        interfaces.join("\n\n"),
    ]
    .join("\n");
    let mut lines = vec![import_line(
        &["Awaitable", "ResolvedScope"],
        HOOKS_PACKAGE,
        &body,
    )];

    lines.extend(imports.lines());
    lines.push(String::new());
    lines.push(body);
    lines.push(String::new());

    Ok(lines.join("\n"))
}

// A location that names a generated member rather than an IR member.
fn member_only(description: &str) -> IrLocation {
    IrLocation {
        member: description.to_owned(),
        operation: None,
    }
}
