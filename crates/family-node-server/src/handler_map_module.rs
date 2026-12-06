//! The handler map module of an api.

use indexmap::IndexSet;
use seampact_family_typescript::{
    ExportNames, ImportClause, import_statement, operation_identifier, string_literal,
};
use seampact_ir::ContractIr;
use seampact_json::{JsonValue, stringify_json};
use seampact_target::{
    ImportSpecifierStyle, IrLocation, Refusal, TargetFailure, relative_module_specifier,
};

use crate::options::{NodeServerOptions, response_settings_of};
use crate::server_runtime_check::SERVER_RUNTIME_PACKAGE;
use crate::server_types::{HANDLERS_MODULE, handler_interface_name};

const NO_BODY_LIMIT: i64 = 0;

/// The largest request body limit of an operation of `ir`, in bytes; 0 when none takes a body.
#[must_use]
pub fn largest_body_limit(ir: &ContractIr) -> i64 {
    ir.operations
        .iter()
        .map(|operation| {
            operation
                .input
                .as_ref()
                .map_or(NO_BODY_LIMIT, |input| input.body_limit_bytes)
        })
        .fold(NO_BODY_LIMIT, i64::max)
}

/// The declarations the handler map module of a framework writes: the handler objects' interfaces,
/// the operation names an override may name, the bindings of each operation to its handler member
/// and the response settings the generated code fixes.
///
/// Two operations whose methods collide are pushed on `refusals`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation name the naming rules cannot derive.
pub fn handler_map_declarations(
    ir: &ContractIr,
    options: &NodeServerOptions,
    framework_module: &str,
    refusals: &mut Vec<Refusal>,
    style: ImportSpecifierStyle,
) -> Result<Vec<String>, TargetFailure> {
    let mut override_names = ExportNames::new(format!("{framework_module} operations"));
    let mut interfaces: IndexSet<String> = IndexSet::new();
    let mut bindings: Vec<String> = Vec::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let handlers = handler_interface_name(ir, operation)?;
        let method = operation_identifier(operation)?;

        override_names.claim(
            &method,
            &IrLocation::operation_location(index, operation.id.clone()),
            refusals,
        );
        bindings.push(format!(
            "  {}: {{ handlers: {}, method: {} }},",
            string_literal(operation.id.as_str()),
            string_literal(&handlers),
            string_literal(&method)
        ));
        interfaces.insert(handlers);
    }

    let operation_names = ir
        .operations
        .iter()
        .map(|operation| operation_identifier(operation).map(|name| string_literal(&name)))
        .collect::<Result<Vec<String>, TargetFailure>>()?;
    let operation_name_union = if operation_names.is_empty() {
        "never".to_owned()
    } else {
        operation_names.join(" | ")
    };
    let mut lines = vec![
        format!(
            "import type {{ HandlerBindings, ResponseSettings }} from \"{SERVER_RUNTIME_PACKAGE}\";"
        ),
        import_statement(
            ImportClause::TypeNamespace("Handlers"),
            &relative_module_specifier(framework_module, HANDLERS_MODULE, style),
        ),
        String::new(),
        "/** The handler objects of the api, keyed by their interface's name. */".to_owned(),
        "interface ContractHandlers {".to_owned(),
    ];

    lines.extend(
        interfaces
            .iter()
            .map(|name| format!("  readonly {name}: Handlers.{name};")),
    );
    lines.extend([
        "}".to_owned(),
        String::new(),
        "/** The operations an override in `operations` names. */".to_owned(),
        format!("type OperationName = {operation_name_union};"),
        String::new(),
        "const HANDLER_BINDINGS: HandlerBindings = {".to_owned(),
    ]);
    lines.extend(bindings);
    lines.extend([
        "};".to_owned(),
        String::new(),
        format!(
            "const GENERATED_SETTINGS: ResponseSettings = {};",
            response_settings_json(options)
        ),
    ]);

    Ok(lines)
}

/// The `ResponseSettings` literal of the options, as the generated modules write it.
#[must_use]
pub fn response_settings_json(options: &NodeServerOptions) -> String {
    let settings = response_settings_of(options);

    stringify_json(&JsonValue::object([
        ("responses", JsonValue::text(settings.responses.as_str())),
        ("bodyValidation", JsonValue::Bool(settings.body_validation)),
    ]))
}
