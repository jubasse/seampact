//! The route table class (`RouteTable.php` `tableFile`): the contract routes in registration
//! order and the option defaults the `Route::seampact()` macro reads, with a `register()` that
//! puts each route behind the access middleware and the app's list for its access kind.

use seampact_code_model::{
    ArrayEntry, ArrayLayout, Declaration, Expression, Method, Modifier, PHP_LARAVEL, PhpClassFile,
    Statement, TypeUse, Visibility, call_on, class_constant, class_declaration, class_members,
    doc_lines, dumped, exported, function_call, index_of, method, public_constant, self_constant,
    static_call, variable,
};
use seampact_ir::ContractIr;
use seampact_plan::server_forms::{AccessKind, SEGMENT_REQUIREMENT};
use seampact_target::TargetFailure;

use crate::convention::{
    ClassRole, LaravelOptions, RouteDefault, RouteEntry, RoutePlan, SettingValue, route_defaults,
};
use crate::php::names::LaravelNames;

/// The Laravel facade the routes are registered on.
pub(crate) const ROUTE_FACADE: &str = "Illuminate\\Support\\Facades\\Route";

/// The CSRF middleware of the `web` group, which only a cookie credential needs.
pub(crate) const FORGERY_MIDDLEWARE: &str =
    "Illuminate\\Foundation\\Http\\Middleware\\PreventRequestForgery";

const MIDDLEWARE_SETTING: &str = "middleware";
const ROUTES_VARIABLE: &str = "route";
const REGISTERED_VARIABLE: &str = "registered";
const ROUTES_CONSTANT: &str = "ROUTES";
const API_CONSTANT: &str = "API";
const ROUTES_TYPE_DOC: &str = "@var list<array{operation: string, method: string, uri: string, placeholders: list<string>, name: string, access: string, signed?: true, cookieless?: true, action: array{class-string, string}}>";

/// The route table class of the api and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
pub(crate) fn route_table_declaration(
    ir: &ContractIr,
    names: &LaravelNames,
    options: &LaravelOptions,
    plan: &RoutePlan,
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let api_id = ir.api.id.as_str();
    let mut file = PhpClassFile::new(&PHP_LARAVEL, names.class_of(ClassRole::Routes)?);
    let mut declaration = class_declaration(
        file.short_name(),
        vec![format!(
            "The contract routes of api '{api_id}', in registration order."
        )],
        vec![Modifier::Final],
    );
    let constants = vec![
        public_constant(API_CONSTANT, Vec::new(), dumped(api_id)),
        public_constant(
            "DEFAULTS",
            doc_lines(
                "The run-time defaults the entry's options set, which `config('seampact.<api>.*')` overrides.",
            ),
            defaults_array(options),
        ),
        public_constant(
            ROUTES_CONSTANT,
            doc_lines(ROUTES_TYPE_DOC),
            routes_array(plan, &mut file),
        ),
    ];
    let register = register_method(names, plan, &mut file)?;

    declaration.members = class_members(constants, vec![register]);

    Ok((file, declaration))
}

// The option defaults, then the empty middleware list of each access kind.
fn defaults_array(options: &LaravelOptions) -> Expression {
    let mut entries: Vec<ArrayEntry> = route_defaults(options).iter().map(default_entry).collect();
    let middleware = AccessKind::ALL
        .iter()
        .map(|kind| ArrayEntry::keyed(dumped(kind.as_str()), empty_list()))
        .collect();

    entries.push(ArrayEntry::keyed(
        dumped(MIDDLEWARE_SETTING),
        Expression::Array {
            layout: ArrayLayout::Wrapped,
            entries: middleware,
        },
    ));

    Expression::Array {
        layout: ArrayLayout::Wrapped,
        entries,
    }
}

fn default_entry(default: &RouteDefault) -> ArrayEntry {
    let value = match default.value {
        SettingValue::Word(word) => dumped(word),
        SettingValue::Flag(flag) => Expression::Boolean(flag),
    };

    ArrayEntry::keyed(dumped(default.name), value)
}

fn empty_list() -> Expression {
    Expression::Array {
        layout: ArrayLayout::Wrapped,
        entries: Vec::new(),
    }
}

fn routes_array(plan: &RoutePlan, file: &mut PhpClassFile) -> Expression {
    let entries = plan
        .ordered()
        .into_iter()
        .map(|route| ArrayEntry::listed(route_array(route, file)))
        .collect();

    Expression::Array {
        layout: ArrayLayout::OnePerLine,
        entries,
    }
}

fn route_array(route: &RouteEntry, file: &mut PhpClassFile) -> Expression {
    let placeholders = route
        .placeholders
        .iter()
        .map(|placeholder| ArrayEntry::listed(dumped(placeholder)))
        .collect();
    let mut entries = vec![
        ArrayEntry::keyed(exported("operation"), exported(&route.operation_id)),
        ArrayEntry::keyed(
            exported("method"),
            exported(&route.method.to_ascii_uppercase()),
        ),
        ArrayEntry::keyed(exported("uri"), exported(&route.uri)),
        ArrayEntry::keyed(
            exported("placeholders"),
            Expression::Array {
                layout: ArrayLayout::Wrapped,
                entries: placeholders,
            },
        ),
        ArrayEntry::keyed(exported("name"), exported(&route.route_name)),
        ArrayEntry::keyed(exported("access"), exported(&route.access_tag)),
    ];

    if route.signed {
        entries.push(ArrayEntry::keyed(
            exported("signed"),
            Expression::Boolean(true),
        ));
    }

    if route.cookieless {
        entries.push(ArrayEntry::keyed(
            exported("cookieless"),
            Expression::Boolean(true),
        ));
    }

    let endpoints = file.name(&route.action.endpoints_class);

    entries.push(ArrayEntry::keyed(
        exported("action"),
        Expression::List(vec![
            class_constant(&endpoints),
            exported(&route.action.method_name),
        ]),
    ));

    Expression::Array {
        layout: ArrayLayout::OnePerLine,
        entries,
    }
}

fn register_method(
    names: &LaravelNames,
    plan: &RoutePlan,
    file: &mut PhpClassFile,
) -> Result<Method, TargetFailure> {
    let route_facade = file.name(ROUTE_FACADE);
    let access = file.name(names.class_of(ClassRole::AccessMiddleware)?);
    let kind_middleware = file.name(&names.runtime("KindMiddleware")?);
    let route = || variable(ROUTES_VARIABLE);
    let kind = if plan.any_signed() {
        Expression::Conditional {
            condition: Box::new(Expression::Parenthesized(Box::new(Expression::Coalesce {
                value: Box::new(index_of(route(), "signed")),
                fallback: Box::new(Expression::Boolean(false)),
            }))),
            then: Box::new(exported(AccessKind::Signed.as_str())),
            otherwise: Box::new(index_of(route(), "access")),
        }
    } else {
        index_of(route(), "access")
    };
    let matched = static_call(
        &route_facade,
        "match",
        vec![
            Expression::List(vec![index_of(route(), "method")]),
            index_of(route(), "uri"),
            index_of(route(), "action"),
        ],
    );
    let with_name = call_on(matched, "name", vec![index_of(route(), "name")]);
    let constrained = call_on(
        with_name,
        "where",
        vec![function_call(
            "array_fill_keys",
            vec![
                index_of(route(), "placeholders"),
                exported(SEGMENT_REQUIREMENT),
            ],
        )],
    );
    let registration = call_on(
        constrained,
        "middleware",
        vec![Expression::List(vec![
            class_constant(&access),
            Expression::Spread(Box::new(static_call(
                &kind_middleware,
                "of",
                vec![self_constant(API_CONSTANT), kind],
            ))),
        ])],
    );
    let body = if plan.all_cookieless() {
        // Every entry carries the key: reading it with a fallback would be an always-true check.
        let forgery = file.name(FORGERY_MIDDLEWARE);

        vec![Statement::Expression(call_on(
            registration,
            "withoutMiddleware",
            vec![class_constant(&forgery)],
        ))]
    } else if plan.any_cookieless() {
        let forgery = file.name(FORGERY_MIDDLEWARE);

        vec![
            Statement::Assign {
                target: variable(REGISTERED_VARIABLE),
                value: registration,
            },
            Statement::If {
                condition: Expression::Coalesce {
                    value: Box::new(index_of(route(), "cookieless")),
                    fallback: Box::new(Expression::Boolean(false)),
                },
                then: vec![Statement::Expression(call_on(
                    variable(REGISTERED_VARIABLE),
                    "withoutMiddleware",
                    vec![class_constant(&forgery)],
                ))],
                otherwise: Vec::new(),
            },
        ]
    } else {
        vec![Statement::Expression(registration)]
    };
    let mut register = method(
        "register",
        Visibility::Public,
        doc_lines(
            "Registers every contract route, in order, inside the caller's route group, each behind the access middleware and the app's list for its access kind.",
        ),
        Vec::new(),
        Some(TypeUse::named("void")),
        Some(vec![Statement::ForEach {
            collection: self_constant(ROUTES_CONSTANT),
            value: ROUTES_VARIABLE.to_owned(),
            body,
        }]),
    );

    register.modifiers = vec![Modifier::Static];

    Ok(register)
}
