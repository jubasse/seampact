//! The `next` module of one api: the route handler built from its route table and handler
//! bindings, and the fixed exports of the Next.js placement. No export is named by an operation.
//! Its relative imports are extensionless, since Turbopack does not map a `.js` specifier to its
//! `.ts`.

use seampact_family_node_server::{
    FrameworkModuleInput, SERVER_RUNTIME_PACKAGE, handler_map_declarations,
};
use seampact_family_typescript::module_specifier_literal;
use seampact_plan::routes::{RefusedSegment, RouterSyntax, refuse_router_segments};
use seampact_target::{ImportSpecifierStyle, Refusal, TargetFailure, relative_module_specifier};

/// The module name of the api's framework module.
pub const NEXT_MODULE: &str = "next";

/// The import style of the generated files.
pub const NEXT_IMPORT_SPECIFIERS: ImportSpecifierStyle = ImportSpecifierStyle::Extensionless;

const HOOKS_MODULE: &str = "hooks";
const ROUTES_MODULE: &str = "routes";

/// Next.js reads a segment such as `:batch` as a param or a wildcard, and one that mixes a
/// placeholder with literal text as one param.
static NEXT_ROUTER_SYNTAX: RouterSyntax = RouterSyntax {
    refused_segments: &[RefusedSegment::Literal, RefusedSegment::Mixed],
};

/// The source of the `next` module; pushes the refusals of the paths and handler names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation name the naming rules cannot derive.
pub fn next_module_source(
    input: &FrameworkModuleInput<'_>,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    refusals.extend(refuse_router_segments(input.ir, &NEXT_ROUTER_SYNTAX));

    let hooks_specifier =
        relative_module_specifier(NEXT_MODULE, HOOKS_MODULE, NEXT_IMPORT_SPECIFIERS);
    let routes_specifier =
        relative_module_specifier(NEXT_MODULE, ROUTES_MODULE, NEXT_IMPORT_SPECIFIERS);
    let mut lines = vec![
        format!("import {{ createNextBoundary }} from \"{SERVER_RUNTIME_PACKAGE}/next\";"),
        format!(
            "import type {{ SeampactHooks }} from {};",
            module_specifier_literal(&hooks_specifier)
        ),
        format!(
            "import {{ CONTRACT_API, type InputRules }} from {};",
            module_specifier_literal(&routes_specifier)
        ),
    ];

    lines.extend(handler_map_declarations(
        input.ir,
        input.options,
        NEXT_MODULE,
        refusals,
        NEXT_IMPORT_SPECIFIERS,
    )?);
    lines.extend([
        String::new(),
        format!(
            "export {{ MAX_CHECKED_ERROR_BODY_BYTES, MAX_RENDERED_ISSUES }} from \"{SERVER_RUNTIME_PACKAGE}\";"
        ),
        String::new(),
        "const boundary = createNextBoundary<SeampactHooks, ContractHandlers, OperationName, InputRules>(CONTRACT_API, GENERATED_SETTINGS, HANDLER_BINDINGS);".to_owned(),
        String::new(),
        "/** The route handler of the api's catch-all `route.ts`, exported there under every method name: `routeHandler({ handlers, hooks })`, where `handlers` holds one object per handler interface, keyed by its name (`{ NotesEndpoints: { ... } }`); runs the boot check. */".to_owned(),
        "export const routeHandler = boundary.routeHandler;".to_owned(),
        "/** The reply of a contract error in the api's format, for the app's own Node.js routes or its `proxy.ts`. */".to_owned(),
        "export const renderContractError = boundary.renderContractError;".to_owned(),
        String::new(),
    ]);

    Ok(lines.join("\n"))
}
