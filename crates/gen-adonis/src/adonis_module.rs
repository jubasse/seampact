//! The `adonis` module of one api: the boundary built from its route table over the `AdonisJS`
//! placement of the Node server runtime, the fixed exports, and the input accessor of each
//! operation, named by the operation.

use seampact_family_node_server::{
    FrameworkModuleInput, SERVER_RUNTIME_PACKAGE, handler_interface_name, largest_body_limit,
    operation_identifier, response_settings_of,
};
use seampact_family_typescript::{ExportNames, string_literal};
use seampact_json::{JsonValue, stringify_json};
use seampact_target::{IrLocation, Refusal, TargetFailure};

use crate::adonis_refusals::adonis_refusals;

/// The module name of the api's framework module.
pub const ADONIS_MODULE: &str = "adonis";

/// The fixed exports; an operation of the same name takes the reserved-name suffix.
const FIXED_EXPORTS: [&str; 5] = [
    "registerRoutes",
    "renderPreRoutingError",
    "renderContractError",
    "LARGEST_BODY_LIMIT",
    "ROUTE_NAMES_BY_ACCESS",
];

/// The module's own local names, which an operation accessor must not shadow either.
const LOCAL_NAMES: [&str; 13] = [
    "boundary",
    "createAdonisBoundary",
    "app",
    "string",
    "routeNamesByAccess",
    "CONTRACT_API",
    "InputRules",
    "OPERATIONS",
    "SeampactHooks",
    "Handlers",
    "LazyController",
    "Controllers",
    "OperationName",
];

const RESERVED_SUFFIX: &str = "_";

/// One operation as the module's `OPERATIONS` table lists it.
struct OperationEntry {
    id: String,
    operation: String,
    endpoints: String,
}

/// The source of the `adonis` module; pushes the refusals of the forms and names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation name the naming rules cannot derive.
pub fn adonis_module_source(
    input: &FrameworkModuleInput<'_>,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    let ir = input.ir;
    let mut names = ExportNames::new(ADONIS_MODULE);
    let reserved: Vec<&str> = FIXED_EXPORTS.into_iter().chain(LOCAL_NAMES).collect();
    let mut entries: Vec<OperationEntry> = Vec::new();

    for operation in &ir.operations {
        entries.push(OperationEntry {
            id: operation.id.as_str().to_owned(),
            operation: operation_identifier(operation)?,
            endpoints: handler_interface_name(ir, operation)?,
        });
    }

    for (index, operation) in ir.operations.iter().enumerate() {
        refusals.extend(adonis_refusals(ir, operation, index));
    }

    let accessors: Vec<String> = ir
        .operations
        .iter()
        .zip(&entries)
        .enumerate()
        .map(|(index, (operation, entry))| {
            let name = if reserved.contains(&entry.operation.as_str()) {
                format!("{}{RESERVED_SUFFIX}", entry.operation)
            } else {
                entry.operation.clone()
            };

            names.claim(
                &name,
                &IrLocation::operation_location(index, operation.id.clone()),
                refusals,
            );

            format!(
                "/** The validated input of '{}': `{name}.input(ctx)`. */\nexport const {name} = boundary.operation<Parameters<Handlers.{}[{}]>[0]>({});",
                entry.id,
                entry.endpoints,
                string_literal(&entry.operation),
                string_literal(&entry.id)
            )
        })
        .collect();
    let mut endpoints: Vec<&str> = Vec::new();

    for entry in &entries {
        if !endpoints.contains(&entry.endpoints.as_str()) {
            endpoints.push(&entry.endpoints);
        }
    }

    let operation_names = entries
        .iter()
        .map(|entry| string_literal(&entry.operation))
        .collect::<Vec<_>>()
        .join(" | ");
    let mut lines = vec![
        r#"import string from "@adonisjs/core/helpers/string";"#.to_owned(),
        r#"import app from "@adonisjs/core/services/app";"#.to_owned(),
        format!(
            "import {{ createAdonisBoundary, type LazyController, routeNamesByAccess }} from \"{SERVER_RUNTIME_PACKAGE}/adonis\";"
        ),
        r#"import type * as Handlers from "./handlers.js";"#.to_owned(),
        r#"import type { SeampactHooks } from "./hooks.js";"#.to_owned(),
        r#"import { CONTRACT_API, type InputRules } from "./routes.js";"#.to_owned(),
        String::new(),
        "/** The controller of each handler interface, as a lazy import of its module. */"
            .to_owned(),
        "interface Controllers {".to_owned(),
    ];

    lines.extend(
        endpoints
            .iter()
            .map(|name| format!("  readonly {name}: LazyController<Handlers.{name}>;")),
    );
    lines.extend([
        "}".to_owned(),
        String::new(),
        format!("type OperationName = {operation_names};"),
        String::new(),
        format!("const OPERATIONS = {} as const;", operations_json(&entries)),
        String::new(),
        format!(
            "const boundary = createAdonisBoundary<SeampactHooks, Controllers, OperationName, InputRules>(CONTRACT_API, {}, OPERATIONS, {{ appService: () => app, string }});",
            response_settings_json(input)
        ),
        String::new(),
        "/** Adds the api's routes to the router and runs the boot check; call it from start/routes.ts. */".to_owned(),
        "export const registerRoutes = boundary.registerRoutes;".to_owned(),
        "/** Renders, on a contract path, a refusal raised before the boundary; false when it does nothing. */".to_owned(),
        "export const renderPreRoutingError = boundary.renderPreRoutingError;".to_owned(),
        "/** Writes a contract error in the api's format from the app's exception handler; false off a contract route. */".to_owned(),
        "export const renderContractError = boundary.renderContractError;".to_owned(),
        "/** The largest route body limit; the bodyparser's json.limit must be at least this. */".to_owned(),
        format!("export const LARGEST_BODY_LIMIT = {};", largest_body_limit(ir)),
        "/** The route names per access kind, for app middleware that skips public or optional routes. */".to_owned(),
        "export const ROUTE_NAMES_BY_ACCESS = routeNamesByAccess(CONTRACT_API, OPERATIONS);".to_owned(),
        String::new(),
        accessors.join("\n\n"),
        String::new(),
    ]);

    Ok(lines.join("\n"))
}

fn operations_json(entries: &[OperationEntry]) -> String {
    let listed = entries
        .iter()
        .map(|entry| {
            JsonValue::object([
                ("id", JsonValue::text(&entry.id)),
                ("operation", JsonValue::text(&entry.operation)),
                ("endpoints", JsonValue::text(&entry.endpoints)),
            ])
        })
        .collect();

    stringify_json(&JsonValue::Array(listed))
}

fn response_settings_json(input: &FrameworkModuleInput<'_>) -> String {
    let settings = response_settings_of(input.options);

    stringify_json(&JsonValue::object([
        ("responses", JsonValue::text(settings.responses.as_str())),
        ("bodyValidation", JsonValue::Bool(settings.body_validation)),
    ]))
}
