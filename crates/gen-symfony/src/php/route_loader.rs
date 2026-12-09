//! The api's route loader, tagged `routing.loader` (`RouteLoaderFile.php`): it serves the
//! `seampact` type for its own api key only and registers each operation as
//! `seampact.<api>.<operationId>`, pointing at the endpoints interface's method, with the
//! operation id under `_seampact_operation`.

use seampact_code_model::{
    Argument, ArrayEntry, ArrayLayout, Declaration, Expression, Modifier, PHP, Parameter,
    PhpClassFile, Statement, TypeUse, Visibility, call_on, class_declaration, class_members,
    doc_lines, dumped, index_of, instance, method, named_argument, parameter, public_constant,
    self_constant, variable,
};
use seampact_ir::ContractIr;
use seampact_plan::server_forms::route_name;
use seampact_plan::target_options::{FrameworkEtagMode, ResponsesMode};
use seampact_target::TargetFailure;

use crate::convention::{ClassRole, LoaderRoute};
use crate::php::names::SymfonyNames;
use crate::php::syntax::{class_name_of, exclude_attribute};

const LOADER_CLASS: &str = "Symfony\\Component\\Config\\Loader\\Loader";
const ROUTE_COLLECTION_CLASS: &str = "Symfony\\Component\\Routing\\RouteCollection";
const ROUTE_CLASS: &str = "Symfony\\Component\\Routing\\Route";
const ROUTES_DOC: &str = "Each operation's route, literal segments first per path depth.\n@var list<array{operation: string, method: string, path: string, name: string, controller: array{class-string, string}}>";
const DEFAULTS_DOC: &str = "The run-time defaults the entry's options set; the bundle configuration overrides `responses`.";

/// The run-time defaults the entry's options set, which the loader's `DEFAULTS` holds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LoaderDefaults {
    /// What a reply outside the contract does.
    pub responses: ResponsesMode,
    /// Whether the JSON success replies are validated.
    pub body_validation: bool,
    /// What happens to an `ETag` the framework adds.
    pub framework_etag: FrameworkEtagMode,
    /// False leaves a request the contract does not serve to the app.
    pub catch_all: bool,
}

/// The route loader class and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation with no names.
pub(crate) fn route_loader_declaration(
    ir: &ContractIr,
    names: &SymfonyNames,
    routes: &[LoaderRoute],
    defaults: LoaderDefaults,
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let mut file = PhpClassFile::new(&PHP, names.class_of(ClassRole::RouteLoader)?);
    let api_key = names.api_key();
    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines(&format!(
            "The routes of the contract, imported once from the app's routing configuration:\n\n    resource: {api_key}\n    type: seampact"
        )),
        vec![Modifier::Final],
    );

    declaration.attributes = vec![exclude_attribute(&mut file)];
    declaration.extends = vec![TypeUse::named(&file.type_name(LOADER_CLASS))];

    let mut table = Vec::with_capacity(routes.len());

    for route in routes {
        let operation_names = names.layout.operation(&route.operation_id).ok_or_else(|| {
            seampact_diagnostics::InternalError::new(format!(
                "The operation '{}' has a route and no names.",
                route.operation_id
            ))
        })?;

        table.push(ArrayEntry::listed(wrapped(vec![
            keyed("operation", dumped(&route.operation_id)),
            keyed("method", dumped(&route.method)),
            keyed("path", dumped(&route.path)),
            keyed(
                "name",
                dumped(&route_name(ir.api.id.as_str(), &route.operation_id)),
            ),
            keyed(
                "controller",
                wrapped(vec![
                    ArrayEntry::listed(class_name_of(&mut file, &operation_names.endpoints)),
                    ArrayEntry::listed(dumped(&operation_names.method)),
                ]),
            ),
        ])));
    }

    let route_collection = file.name(ROUTE_COLLECTION_CLASS);
    let route_class = file.name(ROUTE_CLASS);
    let collection_type = file.type_name(ROUTE_COLLECTION_CLASS);
    let constants = vec![
        public_constant("TYPE", Vec::new(), dumped("seampact")),
        public_constant("RESOURCE", Vec::new(), dumped(api_key)),
        public_constant(
            "OPERATION_DEFAULT",
            Vec::new(),
            dumped("_seampact_operation"),
        ),
        public_constant(
            "DEFAULTS",
            doc_lines(DEFAULTS_DOC),
            wrapped(vec![
                keyed("responses", dumped(defaults.responses.as_str())),
                keyed(
                    "body_validation",
                    Expression::Boolean(defaults.body_validation),
                ),
                keyed("framework_etag", dumped(defaults.framework_etag.as_str())),
                keyed("catch_all", Expression::Boolean(defaults.catch_all)),
            ]),
        ),
        public_constant("ROUTES", doc_lines(ROUTES_DOC), wrapped(table)),
    ];

    declaration.members = class_members(
        constants,
        vec![
            supports_method(),
            load_method(&collection_type, &route_collection, &route_class),
        ],
    );

    Ok((file, declaration))
}

fn supports_method() -> seampact_code_model::Method {
    let condition = Expression::Logical {
        operator: seampact_code_model::LogicalOperator::And,
        operands: vec![
            Expression::Binary {
                left: Box::new(variable("type")),
                operator: seampact_code_model::BinaryOperator::Equal,
                right: Box::new(self_constant("TYPE")),
            },
            Expression::Binary {
                left: Box::new(variable("resource")),
                operator: seampact_code_model::BinaryOperator::Equal,
                right: Box::new(self_constant("RESOURCE")),
            },
        ],
    };

    method(
        "supports",
        Visibility::Public,
        Vec::new(),
        loader_parameters(),
        Some(TypeUse::named("bool")),
        Some(vec![Statement::Return(Some(condition))]),
    )
}

fn load_method(
    collection_type: &str,
    route_collection: &str,
    route_class: &str,
) -> seampact_code_model::Method {
    let route = variable("route");
    let controller = index_of(route.clone(), "controller");
    let defaults = Expression::Array {
        layout: ArrayLayout::Inline,
        entries: vec![
            keyed(
                "_controller",
                Expression::Concat(vec![
                    Expression::Index {
                        target: Box::new(controller.clone()),
                        index: Box::new(Expression::Integer(0)),
                    },
                    dumped("::"),
                    Expression::Index {
                        target: Box::new(controller),
                        index: Box::new(Expression::Integer(1)),
                    },
                ]),
            ),
            ArrayEntry::keyed(
                self_constant("OPERATION_DEFAULT"),
                index_of(route.clone(), "operation"),
            ),
        ],
    };
    let new_route = instance(
        route_class,
        vec![
            Argument::positional(index_of(route.clone(), "path")),
            Argument::positional(variable("defaults")),
            named_argument(
                "methods",
                Expression::List(vec![index_of(route.clone(), "method")]),
            ),
        ],
    );

    method(
        "load",
        Visibility::Public,
        Vec::new(),
        loader_parameters(),
        Some(TypeUse::named(collection_type)),
        Some(vec![
            Statement::Assign {
                target: variable("routes"),
                value: instance(route_collection, Vec::new()),
            },
            Statement::ForEach {
                collection: self_constant("ROUTES"),
                value: "route".to_owned(),
                body: vec![
                    Statement::Assign {
                        target: variable("defaults"),
                        value: defaults,
                    },
                    Statement::Expression(call_on(
                        variable("routes"),
                        "add",
                        vec![index_of(route, "name"), new_route],
                    )),
                ],
            },
            Statement::BlankLine,
            Statement::Return(Some(variable("routes"))),
        ]),
    )
}

// `mixed $resource, ?string $type = null`.
fn loader_parameters() -> Vec<Parameter> {
    let mut type_parameter = parameter("type", Some(TypeUse::named("string").nullable()));

    type_parameter.default = Some(Expression::Null);

    vec![
        parameter("resource", Some(TypeUse::named("mixed"))),
        type_parameter,
    ]
}

fn keyed(key: &str, value: Expression) -> ArrayEntry {
    ArrayEntry::keyed(dumped(key), value)
}

fn wrapped(entries: Vec<ArrayEntry>) -> Expression {
    Expression::Array {
        layout: ArrayLayout::Wrapped,
        entries,
    }
}
