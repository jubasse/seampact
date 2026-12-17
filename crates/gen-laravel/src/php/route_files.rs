//! The two PHP scripts the target writes beside its classes (`RouteTable.php` `routesFile` and
//! `configFile`, `RoutesForm.php`): the `routes.php` the app requires from its own routes file
//! under `routes: file`, and the `config.php` the service provider publishes.

use std::collections::BTreeSet;

use seampact_code_model::{
    ArrayEntry, ArrayLayout, Expression, Import, ImportKind, Item, PHP, SourceFile, Statement,
    call_on, class_constant, dumped, exported, function_call, short_name_of, static_call,
};
use seampact_ir::ContractIr;
use seampact_plan::server_forms::{AccessKind, SEGMENT_REQUIREMENT};
use seampact_target::TargetFailure;

use crate::convention::{
    ClassRole, LaravelOptions, PUBLIC_ORIGIN_SETTING, RouteEntry, RoutePlan, config_env_prefix,
    route_defaults,
};
use crate::php::names::LaravelNames;
use crate::php::route_table::{FORGERY_MIDDLEWARE, ROUTE_FACADE};

/// The path of the routes script under the output directory.
pub(crate) const ROUTES_FILE: &str = "routes.php";

/// The path of the config script under the output directory.
pub(crate) const CONFIG_FILE: &str = "config.php";

const ROUTE_FACADE_SHORT_NAME: &str = "Route";

/// The `routes.php` the app requires from its own routes file: one `Route::` line per operation.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
pub(crate) fn routes_script(
    ir: &ContractIr,
    names: &LaravelNames,
    plan: &RoutePlan,
) -> Result<SourceFile, TargetFailure> {
    let api_id = ir.api.id.as_str();
    let kind_middleware_class = names.runtime("KindMiddleware")?;
    let access_class = names.class_of(ClassRole::AccessMiddleware)?;
    let mut imports: BTreeSet<String> = BTreeSet::from([
        ROUTE_FACADE.to_owned(),
        access_class.to_owned(),
        kind_middleware_class.clone(),
    ]);
    let mut statements = vec![Statement::Comment(format!(
        "The contract routes of api '{api_id}'; require this file inside the route group that serves them."
    ))];

    for route in plan.ordered() {
        imports.insert(route.action.endpoints_class.clone());

        if route.cookieless {
            imports.insert(FORGERY_MIDDLEWARE.to_owned());
        }

        statements.push(Statement::Expression(route_statement(
            route,
            api_id,
            short_name_of(&PHP, access_class),
            short_name_of(&PHP, &kind_middleware_class),
        )));
    }

    Ok(SourceFile {
        namespace: None,
        doc: Vec::new(),
        import_groups: vec![
            imports
                .into_iter()
                .map(|path| Import {
                    path,
                    alias: None,
                    kind: ImportKind::Class,
                })
                .collect(),
        ],
        items: vec![Item::Script(statements)],
    })
}

fn route_statement(
    route: &RouteEntry,
    api_id: &str,
    access: &str,
    kind_middleware: &str,
) -> Expression {
    let action = Expression::List(vec![
        class_constant(short_name_of(&PHP, &route.action.endpoints_class)),
        exported(&route.action.method_name),
    ]);
    let registered = static_call(
        ROUTE_FACADE_SHORT_NAME,
        &route.method,
        vec![exported(&route.uri), action],
    );
    let mut chain = call_on(registered, "name", vec![exported(&route.route_name)]);

    if !route.placeholders.is_empty() {
        let requirements = route
            .placeholders
            .iter()
            .map(|placeholder| ArrayEntry::keyed(dumped(placeholder), dumped(SEGMENT_REQUIREMENT)))
            .collect();

        chain = call_on(
            chain,
            "where",
            vec![Expression::Array {
                layout: ArrayLayout::Wrapped,
                entries: requirements,
            }],
        );
    }

    chain = call_on(
        chain,
        "middleware",
        vec![Expression::List(vec![
            class_constant(access),
            Expression::Spread(Box::new(static_call(
                kind_middleware,
                "of",
                vec![exported(api_id), exported(route.access_kind.as_str())],
            ))),
        ])],
    );

    if route.cookieless {
        chain = call_on(
            chain,
            "withoutMiddleware",
            vec![class_constant(short_name_of(&PHP, FORGERY_MIDDLEWARE))],
        );
    }

    chain
}

/// The `config.php` the provider publishes: each setting read from an `env()` variable,
/// `SEAMPACT_<API>_<SETTING>`, falling back to the route table's `DEFAULTS` so a regenerate
/// with other options still reaches a file published earlier, and the empty middleware lists.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the route table was not claimed.
pub(crate) fn config_script(
    ir: &ContractIr,
    names: &LaravelNames,
    options: &LaravelOptions,
) -> Result<SourceFile, TargetFailure> {
    let api_id = ir.api.id.as_str();
    let prefix = config_env_prefix(api_id);
    let routes_class = names.class_of(ClassRole::Routes)?;
    let defaults = short_name_of(&PHP, routes_class).to_owned();
    let mut entries: Vec<ArrayEntry> = Vec::new();

    for default in route_defaults(options) {
        let variable = exported(&format!("{prefix}{}", default.name.to_ascii_uppercase()));
        let fallback = Expression::Index {
            target: Box::new(Expression::StaticMember {
                class: defaults.clone(),
                name: "DEFAULTS".to_owned(),
            }),
            index: Box::new(exported(default.name)),
        };

        entries.push(ArrayEntry::keyed(
            exported(default.name),
            function_call("env", vec![variable, fallback]),
        ));
    }

    let public_origin = exported(&format!(
        "{prefix}{}",
        PUBLIC_ORIGIN_SETTING.to_ascii_uppercase()
    ));

    entries.push(ArrayEntry::keyed(
        exported(PUBLIC_ORIGIN_SETTING),
        function_call("env", vec![public_origin]),
    ));
    entries.push(ArrayEntry::keyed(
        exported("middleware"),
        Expression::Array {
            layout: ArrayLayout::OnePerLine,
            entries: AccessKind::ALL
                .iter()
                .map(|kind| {
                    ArrayEntry::keyed(
                        exported(kind.as_str()),
                        Expression::Array {
                            layout: ArrayLayout::OnePerLine,
                            entries: Vec::new(),
                        },
                    )
                })
                .collect(),
        },
    ));

    let statements = vec![
        Statement::Comment(format!(
            "The run-time settings of api '{api_id}', read as config('seampact.{api_id}.*'); an operation's own settings go under 'operations'."
        )),
        Statement::Return(Some(Expression::Array {
            layout: ArrayLayout::OnePerLine,
            entries,
        })),
    ];

    Ok(SourceFile {
        namespace: None,
        doc: Vec::new(),
        import_groups: vec![vec![Import {
            path: routes_class.to_owned(),
            alias: None,
            kind: ImportKind::Class,
        }]],
        items: vec![Item::Script(statements)],
    })
}
