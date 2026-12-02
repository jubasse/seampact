//! The Express target: the `express` module of each api, over the Express placement of
//! `@seampact/server-runtime`.

use seampact_target::{BasePathRouting, Refusal, TargetFailure, TargetId};

use crate::handler_map_module::{handler_map_declarations, largest_body_limit};
use crate::node_framework::{
    FrameworkArtefacts, FrameworkModuleInput, FrameworkRow, NODE_SERVER_CONSUMES, NodeFramework,
    node_server_metadata,
};
use crate::node_server::NodeServer;
use crate::server_runtime_check::SERVER_RUNTIME_PACKAGE;

const EXPRESS_MODULE: &str = "express";

const EXPRESS_ROW: FrameworkRow = FrameworkRow {
    id: TargetId::new("express"),
    package: "@seampact/codegen-express",
    artefacts: FrameworkArtefacts::Boundary,
    consumes: NODE_SERVER_CONSUMES,
    framework_docs_off_fix: Some("this framework writes no document of its own; remove the key"),
    import_specifiers: None,
    base_paths: BasePathRouting::Shared,
    own_refusal_codes: &[],
};

/// The Express framework.
pub static EXPRESS_FRAMEWORK: NodeFramework = NodeFramework::thin(
    node_server_metadata(&EXPRESS_ROW),
    EXPRESS_MODULE,
    express_module_source,
);

/// The Express target, the instance the registry holds.
pub static EXPRESS: NodeServer = NodeServer {
    framework: &EXPRESS_FRAMEWORK,
};

fn express_module_source(
    input: &FrameworkModuleInput<'_>,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    let mut lines = vec![
        r#"import express from "express";"#.to_owned(),
        format!("import {{ createExpressBoundary }} from \"{SERVER_RUNTIME_PACKAGE}/express\";"),
        r#"import type { SeampactHooks } from "./hooks.js";"#.to_owned(),
        r#"import { CONTRACT_API, type InputRules } from "./routes.js";"#.to_owned(),
    ];

    lines.extend(handler_map_declarations(
        input.ir,
        input.options,
        EXPRESS_MODULE,
        refusals,
        input.import_specifiers,
    )?);
    lines.extend([
        String::new(),
        format!(
            "export {{ MAX_CHECKED_ERROR_BODY_BYTES, MAX_RENDERED_ISSUES }} from \"{SERVER_RUNTIME_PACKAGE}\";"
        ),
        String::new(),
        "const boundary = createExpressBoundary<SeampactHooks, ContractHandlers, InputRules>(express, CONTRACT_API, GENERATED_SETTINGS, HANDLER_BINDINGS);".to_owned(),
        String::new(),
        "/** The api's router: `app.use(router({ handlers, hooks }))`, at the app's root; `handlers` holds one object per handler interface, keyed by its name (`{ NotesEndpoints: { ... } }`); runs the boot check. */".to_owned(),
        "export const router = boundary.router<OperationName>;".to_owned(),
        "/** The framework-route boot check: call it with the app once every route is mounted, before it listens. */".to_owned(),
        "export const checkFrameworkRoutes = boundary.checkFrameworkRoutes;".to_owned(),
        "/** An error middleware for refusals raised before the router; mount it after the router. */".to_owned(),
        "export const preRoutingErrorHandler = boundary.preRoutingErrorHandler;".to_owned(),
        "/** Renders a refusal raised before the router on a contract path, or its 404; false when it does nothing. */".to_owned(),
        "export const renderPreRoutingError = boundary.renderPreRoutingError;".to_owned(),
        "/** Writes a contract error in the api's format, for an app error middleware. */".to_owned(),
        "export const renderContractError = boundary.renderContractError;".to_owned(),
        "/** True on a request a contract route serves, for app middleware that skips contract routes. */".to_owned(),
        "export const isContractRoute = boundary.isContractRoute;".to_owned(),
        "/** The `verify` function of an app-wide JSON parser mounted before the router: keeps the raw body of signed routes. */".to_owned(),
        "export const keepRawBody = boundary.keepRawBody;".to_owned(),
        "/** The largest route body limit; an app-wide JSON parser before the router needs at least this. */".to_owned(),
        format!("export const LARGEST_BODY_LIMIT = {};", largest_body_limit(input.ir)),
        String::new(),
    ]);

    Ok(lines.join("\n"))
}
