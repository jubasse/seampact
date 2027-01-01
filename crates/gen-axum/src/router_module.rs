//! The `router` module: the axum router of an api, with the steps around each of its handlers.

mod access_steps;
mod asked_bucket;
mod open_variant;
mod planned_route;
mod route_steps;

use indexmap::{IndexMap, IndexSet};
use seampact_family_rust::{
    EndpointsNames, RustNames, RustWriter, UnknownPaths, hook_requests, string_literal,
};
use seampact_ir::{ContractIr, Operation};
use seampact_plan::routes::{
    RefusedSegment, RouterSyntax, compare_route_specificity, is_whole_placeholder,
    refuse_router_segments,
};
use seampact_plan::server_forms::Refusals;
use seampact_target::{GENERATOR_VERSION, IrLocation};

use planned_route::{PlannedRoute, planned_route, refuse_waiting_api_members, scope_value_names};
use route_steps::write_route_steps;

/// The type through which a hook sees the request, as the `hooks` module names it.
pub const REQUEST_VIEW: &str = "::seampact_axum::HookRequest";

/// axum panics on a static segment that starts with `:` or `*`. The `contract` module refuses the other segments no
/// router reads.
static AXUM_SYNTAX: RouterSyntax = RouterSyntax {
    refused_segments: &[RefusedSegment::Literal],
};

const CRATE_IMPORTS: &str = "\
use ::seampact_axum::{
    BootError, HookRequest, Options, catch_panic, method_router, read_request, request_headers,
    respond, store_spawner,
};
use ::seampact_runtime::{
    Claimed, Failure, FieldDirection, IdempotencyStore, Purpose, ThrottleBucket, UrlForm,
    throttle_key,
};

use super::{contract, handlers, hooks, operations, rules, schemas, validate};
";

const ROUTER_DOC: &str = "\
/// The router of the api, which the app adds to its own with `Router::merge`.";

const STORE_DOC: &str = "\
///
/// The `store` keeps the replies a retry gets again. Every router of the api shares one, and it forgets each claim
/// when its lifetime ends.";

const ERRORS_DOC: &str = "\
///
/// # Errors
///
/// What keeps the api from starting, such as an option that is not usable.";

const NOT_SERVED: &str = "\
/// The answer to a path under those of the api that no operation has, for the fallback of the app; none for a path of
/// the app.
///
/// An app that merges the routers of several apis asks the function of each.
pub fn not_served(uri: &Uri) -> Option<Response> {
    ::seampact_axum::not_served(&contract::API, uri)
}";

/// How far a bound that takes its own line is from its parameter.
const BOUND_INDENT: &str = "    ";
/// The widest chain of three calls or more `rustfmt` keeps on one line (`chain_width`).
const CHAIN_WIDTH: usize = 60;

/// The text of the `router` module of `ir`, whose paths are under `mount`: a constructor that takes the app's
/// handlers, hooks and input rules, and one route per path shape.
///
/// Two paths that differ only by the names of their parameters have one shape, since axum refuses two routes for it.
/// `unknown_paths` left to the app writes no `not_served`.
/// A form this target does not serve yet is refused through `refusals`; the text is then not complete.
pub fn router_module(
    ir: &ContractIr,
    names: &RustNames,
    mount: &str,
    unknown_paths: UnknownPaths,
    refusals: &mut Refusals,
) -> String {
    refusals.add_at_free_places(refuse_router_segments(ir, &AXUM_SYNTAX));
    refuse_waiting_api_members(ir, refusals);

    let mut operations: Vec<(usize, &Operation)> = ir.operations.iter().enumerate().collect();

    operations.sort_by(|(_, left), (_, right)| compare_route_specificity(&left.path, &right.path));

    let questions = hook_requests(ir, names, REQUEST_VIEW, refusals);
    let routes: Vec<PlannedRoute<'_>> = operations
        .into_iter()
        .filter_map(|(index, operation)| {
            let at = IrLocation::operation_location(index, operation.id.clone());

            planned_route(ir, names, &questions, operation, &at, refusals)
        })
        .collect();
    let mut writer = RustWriter::new();

    // A name `RustNames` lacks was refused there.
    let (Some(hooks_trait), Some(rules_trait)) =
        (&names.hooks.hooks_trait, &names.input_rules_trait)
    else {
        return writer.finish();
    };

    write_imports(&mut writer, unknown_paths);

    let bounds = Bounds {
        handler_traits: names
            .endpoints
            .iter()
            .map(|endpoints| HandlerBound::new(ir, names, endpoints))
            .collect(),
        hooks_trait: format!("hooks::{hooks_trait}"),
        rules_trait: format!("rules::{rules_trait}"),
        needs_store: routes.iter().any(|route| route.is_idempotent),
    };

    writer.blank_line();
    write_server(&mut writer, &bounds);
    writer.blank_line();
    write_constructor(&mut writer, &bounds, &routes, mount);

    if unknown_paths == UnknownPaths::AnsweredByApi {
        writer.blank_line();

        for line in NOT_SERVED.lines() {
            writer.line(line);
        }
    }

    let parameters = bounds.type_parameters();

    writer.blank_line();
    writer.line(&format!("impl<{parameters}> Server<{parameters}>"));
    writer.line("where");
    writer.indented(|clause| bounds.write(clause));
    writer.line("{");
    writer.indented(|body| {
        for (index, route) in routes.iter().enumerate() {
            if index > 0 {
                body.blank_line();
            }

            write_route_steps(body, route, &bounds);
        }
    });
    writer.line("}");

    writer.finish()
}

/// The traits of what the app gives, as the module names them.
struct Bounds {
    handler_traits: Vec<HandlerBound>,
    hooks_trait: String,
    rules_trait: String,
    /// Whether an operation is idempotent, so that the app gives a store.
    needs_store: bool,
}

/// The bound of one trait of handlers, whose values of the scopes are those of the hooks.
struct HandlerBound {
    path: String,
    /// The associated types of the trait, each bound to the one of the hooks.
    scope_types: Vec<String>,
}

impl HandlerBound {
    fn new(ir: &ContractIr, names: &RustNames, endpoints: &EndpointsNames) -> Self {
        let scope_types: IndexSet<&str> = ir
            .operations
            .iter()
            .filter(|operation| endpoints.operations.contains(operation.id.as_str()))
            .flat_map(|operation| scope_value_names(names, operation))
            .map(|value| value.type_name.as_str())
            .collect();

        Self {
            path: format!("handlers::{}", endpoints.trait_name),
            scope_types: scope_types
                .into_iter()
                .map(|name| format!("{name} = H::{name}"))
                .collect(),
        }
    }

    fn on_one_line(&self) -> String {
        if self.scope_types.is_empty() {
            return self.path.clone();
        }

        format!("{}<{}>", self.path, self.scope_types.join(", "))
    }
}

impl Bounds {
    /// The type parameters of what the app gives.
    const fn type_parameters(&self) -> &'static str {
        if self.needs_store {
            "A, H, R, I"
        } else {
            "A, H, R"
        }
    }

    /// Writes the bounds of these parameters, inside a `where`.
    fn write(&self, clause: &mut RustWriter) {
        let traits: Vec<String> = self
            .handler_traits
            .iter()
            .map(HandlerBound::on_one_line)
            .collect();
        let on_one_line = format!("A: {},", traits.join(" + "));

        if clause.fits(&on_one_line) {
            clause.line(&on_one_line);
        } else {
            self.write_handlers_below(clause);
        }

        clause.line(&format!("H: {},", self.hooks_trait));
        clause.line(&format!("R: {},", self.rules_trait));

        if self.needs_store {
            clause.line("I: IdempotencyStore,");
        }
    }

    /// Writes the bounds of the handlers, one to a line. `rustfmt` puts what follows a bound of several lines beside
    /// its end, and shifts the arguments of the first bound too.
    fn write_handlers_below(&self, clause: &mut RustWriter) {
        let mut start = "A: ".to_owned();

        for (index, bound) in self.handler_traits.iter().enumerate() {
            let is_last = index + 1 == self.handler_traits.len();
            let end = if is_last { "," } else { "" };
            let on_one_line = format!("{start}{}{end}", bound.on_one_line());

            if bound.scope_types.is_empty() || clause.fits(&on_one_line) {
                clause.line(&on_one_line);
                start = format!("{BOUND_INDENT}+ ");

                continue;
            }

            clause.line(&format!("{start}{}<", bound.path));

            for scope_type in &bound.scope_types {
                clause.line(&format!("{BOUND_INDENT}{BOUND_INDENT}{scope_type},"));
            }

            start = format!("{BOUND_INDENT}> + ");

            if is_last {
                clause.line(&format!("{BOUND_INDENT}>,"));
            }
        }
    }
}

fn write_imports(writer: &mut RustWriter, unknown_paths: UnknownPaths) {
    writer.line("use ::std::sync::Arc;");
    writer.line("use ::std::time::Duration;");
    writer.blank_line();
    writer.line("use ::axum::Router;");
    writer.line("use ::axum::extract::{Request, State};");

    if unknown_paths == UnknownPaths::AnsweredByApi {
        writer.line("use ::axum::http::Uri;");
    }

    writer.line("use ::axum::response::Response;");

    for line in CRATE_IMPORTS.lines() {
        writer.line(line);
    }
}

fn write_server(writer: &mut RustWriter, bounds: &Bounds) {
    let parameters = bounds.type_parameters();

    writer.line("/// What the app gives the router, behind the one pointer its routes share.");
    writer.block(&format!("struct Server<{parameters}>"), |fields| {
        fields.line("api: A,");
        fields.line("hooks: H,");
        fields.line("rules: R,");

        if bounds.needs_store {
            fields.line("store: Arc<I>,");
        }
    });
}

fn write_constructor(
    writer: &mut RustWriter,
    bounds: &Bounds,
    routes: &[PlannedRoute<'_>],
    mount: &str,
) {
    let store_doc = if bounds.needs_store { STORE_DOC } else { "" };
    let mut arguments = vec!["api: A", "hooks: H", "rules: R"];

    if bounds.needs_store {
        arguments.push("store: Arc<I>");
    }

    arguments.push("options: Options");

    for line in [ROUTER_DOC, store_doc, ERRORS_DOC]
        .into_iter()
        .flat_map(str::lines)
    {
        writer.line(line);
    }

    writer.signature(
        &format!("pub fn router<S, {}>(", bounds.type_parameters()),
        &arguments.into_iter().map(str::to_owned).collect::<Vec<_>>(),
        ") -> Result<Router<S>, BootError>",
    );
    writer.line("where");
    writer.indented(|clause| {
        clause.line("S: Clone + Send + Sync + 'static,");
        bounds.write(clause);
    });
    writer.line("{");
    writer.indented(|body| {
        let version = string_literal(GENERATOR_VERSION);

        body.line("options");
        body.indented(|steps| {
            steps.line(&format!(
                ".boot_check(&contract::API, {version}, UrlForm::Relative)"
            ));
            steps.line(".finish()?;");
        });
        body.blank_line();

        if bounds.needs_store {
            body.line("let server = Arc::new(Server {");
            body.indented(|fields| {
                for field in ["api,", "hooks,", "rules,", "store,"] {
                    fields.line(field);
                }
            });
            body.line("});");
        } else {
            body.line("let server = Arc::new(Server { api, hooks, rules });");
        }

        body.line("let router = Router::new()");
        body.indented(|chain| {
            for (path, routes) in routes_by_shape(routes, mount) {
                write_route(chain, &path, &routes, bounds);
            }

            chain.line(".with_state(server);");
        });
        body.blank_line();
        body.line("Ok(router)");
    });
    writer.line("}");
}

/// The routes of each path, its parameters named by their place, the most specific path first.
fn routes_by_shape<'routes, 'run>(
    routes: &'routes [PlannedRoute<'run>],
    mount: &str,
) -> IndexMap<String, Vec<&'routes PlannedRoute<'run>>> {
    let mut shapes: IndexMap<String, Vec<&PlannedRoute<'run>>> = IndexMap::new();

    for route in routes {
        let path = positional_path(&format!("{mount}{}", route.path));

        shapes.entry(path).or_default().push(route);
    }

    shapes
}

/// `path` with its parameters named `{p1}`, `{p2}`.
fn positional_path(path: &str) -> String {
    let mut parameters = 0;
    let segments: Vec<String> = path
        .split('/')
        .map(|segment| {
            if !is_whole_placeholder(segment) {
                return segment.to_owned();
            }

            parameters += 1;

            format!("{{p{parameters}}}")
        })
        .collect();

    segments.join("/")
}

/// Writes `.route(path, method_router(..).get(..).post(..))`. The first operation of the path answers the methods it does
/// not serve.
fn write_route(writer: &mut RustWriter, path: &str, routes: &[&PlannedRoute<'_>], bounds: &Bounds) {
    let Some(first) = routes.first() else {
        return;
    };
    let path = string_literal(path);
    let server = format!("Server::<{}>", bounds.type_parameters());
    let handlers: Vec<(&str, String)> = routes
        .iter()
        .map(|route| (route.method, format!("{server}::{}", route.function)))
        .collect();

    writer.line(".route(");
    writer.indented(|arguments| {
        arguments.line(&format!("{path},"));
        write_method_router(arguments, first, &handlers);
    });
    writer.line(")");
}

/// Writes the router of the path of `first`, with a method for each of `handlers`.
fn write_method_router(
    writer: &mut RustWriter,
    first: &PlannedRoute<'_>,
    handlers: &[(&str, String)],
) {
    let operation = format!("&contract::{}_OPERATION", first.table_prefix);
    let path_router = format!("method_router({operation})");
    let calls: Vec<String> = handlers
        .iter()
        .map(|(method, handler)| format!(".{method}({handler})"))
        .collect();
    let on_one_line = format!("{path_router}{},", calls.concat());
    let is_narrow = calls.len() == 1 || on_one_line.len() <= CHAIN_WIDTH;

    if is_narrow && writer.fits(&on_one_line) {
        writer.line(&on_one_line);

        return;
    }

    let write_calls = |chain: &mut RustWriter| {
        for (index, (method, handler)) in handlers.iter().enumerate() {
            let closing = if index + 1 == handlers.len() {
                "),"
            } else {
                ")"
            };

            chain.call(
                &format!(".{method}("),
                std::slice::from_ref(handler),
                closing,
            );
        }
    };

    if writer.fits(&path_router) {
        writer.line(&path_router);
        writer.indented(write_calls);

        return;
    }

    // `rustfmt` puts the calls beside the end of an opening of several lines.
    writer.call("method_router(", &[operation], ")");
    write_calls(writer);
}
