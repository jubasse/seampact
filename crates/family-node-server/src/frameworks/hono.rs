//! The Hono target: the `hono` module of each api, over the Hono placement and the Web-standard
//! modules of `@seampact/server-runtime`.

use seampact_plan::routes::{RefusedSegment, RouterSyntax, refuse_router_segments};
use seampact_target::{BasePathRouting, Refusal, TargetFailure, TargetId};

use crate::handler_map_module::handler_map_declarations;
use crate::node_framework::{
    FrameworkArtefacts, FrameworkModuleInput, FrameworkRow, NODE_SERVER_CONSUMES, NodeFramework,
    node_server_metadata,
};
use crate::node_server::NodeServer;
use crate::server_runtime_check::SERVER_RUNTIME_PACKAGE;

const HONO_MODULE: &str = "hono";

/// Hono reads a segment such as `:batch` as a param or a wildcard, and one that mixes a
/// placeholder with literal text as one param.
static HONO_ROUTER_SYNTAX: RouterSyntax = RouterSyntax {
    refused_segments: &[RefusedSegment::Literal, RefusedSegment::Mixed],
};

const HONO_ROW: FrameworkRow = FrameworkRow {
    id: TargetId::new("hono"),
    package: "@seampact/codegen-hono",
    artefacts: FrameworkArtefacts::Boundary,
    consumes: NODE_SERVER_CONSUMES,
    framework_docs_off_fix: Some("this framework writes no document of its own; remove the key"),
    import_specifiers: None,
    base_paths: BasePathRouting::Shared,
    own_refusal_codes: &[],
};

/// The Hono framework.
pub static HONO_FRAMEWORK: NodeFramework = NodeFramework::thin(
    node_server_metadata(&HONO_ROW),
    HONO_MODULE,
    hono_module_source,
);

/// The Hono target, the instance the registry holds.
pub static HONO: NodeServer = NodeServer {
    framework: &HONO_FRAMEWORK,
};

fn hono_module_source(
    input: &FrameworkModuleInput<'_>,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    refusals.extend(refuse_router_segments(input.ir, &HONO_ROUTER_SYNTAX));

    let mut lines = vec![
        format!("import {{ createHonoBoundary }} from \"{SERVER_RUNTIME_PACKAGE}/hono\";"),
        r#"import type { SeampactHooks } from "./hooks.js";"#.to_owned(),
        r#"import { CONTRACT_API, type InputRules } from "./routes.js";"#.to_owned(),
    ];

    lines.extend(handler_map_declarations(
        input.ir,
        input.options,
        HONO_MODULE,
        refusals,
        input.import_specifiers,
    )?);
    lines.extend([
        String::new(),
        format!(
            "export {{ MAX_CHECKED_ERROR_BODY_BYTES, MAX_RENDERED_ISSUES }} from \"{SERVER_RUNTIME_PACKAGE}\";"
        ),
        String::new(),
        "const boundary = createHonoBoundary<SeampactHooks, ContractHandlers, OperationName, InputRules>(CONTRACT_API, GENERATED_SETTINGS, HANDLER_BINDINGS);".to_owned(),
        String::new(),
        "/** Registers the api on the app that serves: `registerRoutes(app, { handlers, hooks })`, where `handlers` holds one object per handler interface, keyed by its name (`{ NotesEndpoints: { ... } }`); runs the boot check. */".to_owned(),
        "export const registerRoutes = boundary.registerRoutes;".to_owned(),
        "/** The framework-route boot check: call it with the app once every route is added, before it serves. */".to_owned(),
        "export const checkFrameworkRoutes = boundary.checkFrameworkRoutes;".to_owned(),
        "/** The reply of a contract error in the api's format, for the app's `onError`. */".to_owned(),
        "export const renderContractError = boundary.renderContractError;".to_owned(),
        "/** The api's reply to a 401, 403 or 429 app middleware raised on a contract route, for `onError`; undefined otherwise. */".to_owned(),
        "export const renderPreRoutingError = boundary.renderPreRoutingError;".to_owned(),
        "/** True on a request a contract route serves, for app middleware that skips contract routes. */".to_owned(),
        "export const isContractRoute = boundary.isContractRoute;".to_owned(),
        String::new(),
    ]);

    Ok(lines.join("\n"))
}
