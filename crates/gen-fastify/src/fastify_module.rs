//! The `fastify` module of one api: the plugin built from its route table and handler bindings,
//! and the fixed exports of the Fastify placement of the Node server runtime. No export is named
//! by an operation.

use seampact_family_node_server::{
    FrameworkModuleInput, SERVER_RUNTIME_PACKAGE, handler_map_declarations,
};
use seampact_plan::routes::{RefusedSegment, RouterSyntax, refuse_router_segments};
use seampact_target::{Refusal, TargetFailure};

/// The module name of the api's framework module.
pub const FASTIFY_MODULE: &str = "fastify";

/// find-my-way reads a param up to the next `/`, so a segment that mixes a placeholder with
/// literal text is read as one param.
static FASTIFY_ROUTER_SYNTAX: RouterSyntax = RouterSyntax {
    refused_segments: &[RefusedSegment::Mixed],
};

/// The source of the `fastify` module; pushes the refusals of the paths and handler names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation name the naming rules cannot derive.
pub fn fastify_module_source(
    input: &FrameworkModuleInput<'_>,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    refusals.extend(refuse_router_segments(input.ir, &FASTIFY_ROUTER_SYNTAX));

    let mut lines = vec![
        format!("import {{ createFastifyBoundary }} from \"{SERVER_RUNTIME_PACKAGE}/fastify\";"),
        r#"import type { SeampactHooks } from "./hooks.js";"#.to_owned(),
        r#"import { CONTRACT_API, type InputRules } from "./routes.js";"#.to_owned(),
    ];

    lines.extend(handler_map_declarations(
        input.ir,
        input.options,
        FASTIFY_MODULE,
        refusals,
        input.import_specifiers,
    )?);
    lines.extend([
        String::new(),
        format!(
            "export {{ MAX_CHECKED_ERROR_BODY_BYTES, MAX_RENDERED_ISSUES }} from \"{SERVER_RUNTIME_PACKAGE}\";"
        ),
        String::new(),
        "const boundary = createFastifyBoundary<SeampactHooks, ContractHandlers, OperationName, InputRules>(CONTRACT_API, GENERATED_SETTINGS, HANDLER_BINDINGS);".to_owned(),
        String::new(),
        "/** The api's plugin: `await app.register(plugin, { handlers, hooks })`, without a prefix; `handlers` holds one object per handler interface, keyed by its name (`{ NotesEndpoints: { ... } }`); runs the boot check. */".to_owned(),
        "export const plugin = boundary.plugin;".to_owned(),
        "/** Collects the app's routes for the framework-route boot check: call it right after `Fastify()`, before any route. */".to_owned(),
        "export const collectFrameworkRoutes = boundary.collectFrameworkRoutes;".to_owned(),
        "/** Writes a contract error in the api's format, for an app error handler. */".to_owned(),
        "export const renderContractError = boundary.renderContractError;".to_owned(),
        "/** Renders a contract path's 404 or a router error in the api's format, for `setNotFoundHandler` and `frameworkErrors`; false when it does nothing. */".to_owned(),
        "export const renderPreRoutingError = boundary.renderPreRoutingError;".to_owned(),
        "/** True on a request a contract route serves, for an app root hook that skips contract routes. */".to_owned(),
        "export const isContractRoute = boundary.isContractRoute;".to_owned(),
        String::new(),
    ]);

    Ok(lines.join("\n"))
}
