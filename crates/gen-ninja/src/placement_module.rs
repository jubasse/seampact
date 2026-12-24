//! The `ninja` module of an api's package: `GENERATED_BY`, the api's placement (each contract
//! operation's route below the router's prefix, under the URL name of its path; its contract
//! exception base; how its views run; its credentials types), the `<Api>HandlerFactories` the app
//! fills, one function per operation calling its handler method, one view per operation taking
//! the request and one `str` per path placeholder, and `bind_<api>()`, which hands each operation
//! to the runtime with its view. The views are plain functions under `views: sync` and `async
//! def` under `views: async`.

use indexmap::IndexMap;
use seampact_code_model::{
    Argument, CallSplit, Expression, Item, Method, Modifier, Parameter, SourceFile, Statement,
    TypeUse, python_import_groups, python_local_imports,
};
use seampact_diagnostics::InternalError;
use seampact_family_django::PATH_ARGUMENT_PREFIX;
use seampact_family_python::{
    ABC_ALIAS, GENERATED_BY_NAME, HOOKS_ALIAS, NATIVE_DOCS_FILE, OperationTypeNames,
    OperationTypesLayout, PLACEMENT_NAME, RouteEntry, TYPING_ALIAS, credentials_types, factory_of,
    generated_by_statement, handler_factories_declaration, hook_factories_parameter,
    keyword_only_marker, module_import, name_expression, named_argument, operation_registration,
    optional_parameter, or_empty_mapping, parameter, runtime_call, runtime_name, text_expression,
    tuple_literal, typed_parameter, typing_final_declaration, unexpected_error_listener,
};
use seampact_ir::ContractIr;
use seampact_target::{GENERATOR_VERSION, TargetFailure};

use crate::options::NinjaOptions;
use crate::views_mode::ViewsMode;

const RUNTIME_ALIAS: &str = "_runtime";
const RUNTIME_MODULE: &str = "seampact.ninja.runtime";
const HOOKS_MODULE: &str = "seampact.hooks";
const HTTP_ALIAS: &str = "_http";
const NINJA_ALIAS: &str = "_ninja";
const DATACLASSES_ALIAS: &str = "_dataclasses";
const PATHLIB_ALIAS: &str = "_pathlib";
// Each operation's handler call and view: no module alias starts so, whatever the operation's name.
const CALL_PREFIX: &str = "_call_";
const VIEW_PREFIX: &str = "_view_";
const CONTRACT_MODULE: &str = "contract";
const SCHEMAS_MODULE: &str = "schemas";
const HANDLER_FACTORIES_DOC: &str =
    "Builds each endpoints protocol's handlers from the HttpRequest; None fails the boot.";
const BIND_DOC: &str = "Adds the api's Router to `api`; the URLconf prefix of `api.urls` plus `prefix` must equal the entry's mount.";

/// What the placement module reads.
pub(crate) struct PlacementInput<'run> {
    pub(crate) ir: &'run ContractIr,
    pub(crate) layout: &'run OperationTypesLayout,
    /// The `<Op>Proofs` class of the schemas module, for each operation whose body has proofs.
    pub(crate) proof_models: &'run IndexMap<String, String>,
    /// The routes named by path, in registration order.
    pub(crate) routes: &'run [RouteEntry],
    pub(crate) mount: &'run str,
    pub(crate) options: &'run NinjaOptions,
}

/// The `ninja` module of `input`'s api.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout names no types for a routed operation.
pub(crate) fn placement_module(input: &PlacementInput<'_>) -> Result<SourceFile, TargetFailure> {
    let ir = input.ir;
    let layout = input.layout;
    let mut imports = vec![
        module_import("collections.abc", ABC_ALIAS),
        module_import("dataclasses", DATACLASSES_ALIAS),
        module_import("typing", TYPING_ALIAS),
        module_import("django.http", HTTP_ALIAS),
        module_import("ninja", NINJA_ALIAS),
        module_import(RUNTIME_MODULE, RUNTIME_ALIAS),
        module_import(HOOKS_MODULE, HOOKS_ALIAS),
    ];

    if input.options.native_docs {
        imports.push(module_import("pathlib", PATHLIB_ALIAS));
    }

    let operations: Vec<&str> = ir
        .operations
        .iter()
        .map(|operation| operation.id.as_str())
        .filter(|operation_id| layout.operations.contains_key(*operation_id))
        .collect();
    let mut root_names: Vec<&str> = vec![layout.contract_error.as_str()];

    root_names.extend(
        layout
            .credentials
            .values()
            .map(|credentials| credentials.class_name.as_str()),
    );

    for operation_id in &operations {
        let names = operation_names(layout, operation_id)?;

        root_names.extend([
            names.endpoints.as_str(),
            names.request.as_str(),
            names.result.as_str(),
            names.errors.as_str(),
        ]);
        root_names.extend(names.responses.values().map(String::as_str));
    }

    let local_modules: &[&str] = if input.proof_models.is_empty() {
        &[CONTRACT_MODULE]
    } else {
        &[CONTRACT_MODULE, SCHEMAS_MODULE]
    };

    imports.extend(python_local_imports(local_modules, &root_names));

    let mut items = vec![
        Item::Script(vec![generated_by_statement(GENERATOR_VERSION)]),
        Item::Script(vec![placement(input)]),
        Item::Declaration(handler_factories_declaration(
            layout,
            RUNTIME_ALIAS,
            HANDLER_FACTORIES_DOC,
        )),
        Item::Declaration(unexpected_error_listener(
            ir.api.id.as_str(),
            HOOKS_ALIAS,
            layout,
        )),
    ];

    for operation_id in &operations {
        items.push(Item::Function(handler_call(
            layout,
            operation_id,
            input.options.views,
        )?));
    }

    for route in input.routes {
        items.push(Item::Function(view(layout, route, input.options.views)?));
    }

    items.push(Item::Function(bind_function(input)?));

    Ok(SourceFile {
        namespace: None,
        doc: vec![format!(
            "The Django Ninja placement of api '{}'.",
            ir.api.id
        )],
        import_groups: python_import_groups(&imports),
        items,
    })
}

/// The route's path below the router's prefix, which with the `URLconf`'s prefix makes `mount`.
fn router_path(route: &RouteEntry, mount: &str) -> String {
    let mount_depth = if mount.is_empty() {
        0
    } else {
        mount.split('/').count() - 1
    };

    route
        .segments
        .iter()
        .skip(mount_depth)
        .map(|segment| match &segment.attribute {
            None => format!("/{}", segment.text),
            Some(attribute) => format!("/{{{PATH_ARGUMENT_PREFIX}{attribute}}}"),
        })
        .collect()
}

fn operation_names<'layout>(
    layout: &'layout OperationTypesLayout,
    operation_id: &str,
) -> Result<&'layout OperationTypeNames, TargetFailure> {
    layout.operations.get(operation_id).ok_or_else(|| {
        InternalError::new(format!(
            "the layout names no types for operation '{operation_id}'"
        ))
        .into()
    })
}

fn runtime(member: &str) -> Expression {
    runtime_name(RUNTIME_ALIAS, member)
}

fn call_of_runtime(callee: &str, arguments: Vec<Argument>) -> Expression {
    runtime_call(RUNTIME_ALIAS, callee, arguments)
}

fn placement(input: &PlacementInput<'_>) -> Statement {
    let routes: Vec<Expression> = input
        .routes
        .iter()
        .map(|route| route_expression(route, input.mount))
        .collect();
    let mut arguments = vec![
        named_argument("api", text_expression(input.ir.api.id.as_str())),
        named_argument("generated_by", name_expression(GENERATED_BY_NAME)),
        named_argument("mount", text_expression(input.mount)),
        named_argument("routes", Expression::TupleOnePerLine(routes)),
        named_argument("error_base", name_expression(&input.layout.contract_error)),
        named_argument(
            "views",
            runtime(&format!(
                "ViewsMode.{}",
                input.options.views.runtime_member()
            )),
        ),
        credentials_types(RUNTIME_ALIAS, input.layout),
    ];

    arguments.extend(native_docs_argument(input.options));

    typing_final_declaration(
        PLACEMENT_NAME,
        Expression::SplitCall {
            callee: Box::new(runtime("ApiPlacement")),
            arguments,
            split: CallSplit::Explode,
        },
    )
}

fn route_expression(route: &RouteEntry, mount: &str) -> Expression {
    let methods: Vec<&str> = route.methods.iter().map(String::as_str).collect();

    call_of_runtime(
        "OperationRoute",
        vec![
            Argument::positional(text_expression(route.operation_id.as_str())),
            Argument::positional(text_expression(&route.name)),
            Argument::positional(text_expression(&router_path(route, mount))),
            Argument::positional(tuple_literal(&methods)),
        ],
    )
}

// With `nativeDocs`, seampact's operation objects for Ninja's document, read from the generated
// file.
fn native_docs_argument(options: &NinjaOptions) -> Option<Argument> {
    if !options.native_docs {
        return None;
    }

    let file_path = Expression::Call {
        callee: Box::new(Expression::Member {
            target: Box::new(Expression::Call {
                callee: Box::new(name_expression(&format!("{PATHLIB_ALIAS}.Path"))),
                arguments: vec![Argument::positional(name_expression("__file__"))],
            }),
            name: "with_name".to_owned(),
        }),
        arguments: vec![Argument::positional(text_expression(NATIVE_DOCS_FILE))],
    };

    Some(named_argument(
        "native_docs",
        Expression::Call {
            callee: Box::new(runtime("read_native_docs")),
            arguments: vec![Argument::positional(file_path)],
        },
    ))
}

// A sync call narrows the method's result itself: the checkers cannot infer the result union
// through a generic helper.
fn handler_call(
    layout: &OperationTypesLayout,
    operation_id: &str,
    views: ViewsMode,
) -> Result<Method, TargetFailure> {
    let names = operation_names(layout, operation_id)?;
    let method = format!("endpoints.{}", names.method);
    let parameters = vec![
        typed_parameter("endpoints", TypeUse::named(&names.endpoints)),
        typed_parameter("request", TypeUse::named(&names.request)),
    ];
    let name = format!("{CALL_PREFIX}{}", names.method);

    if views == ViewsMode::Async {
        let call = Expression::Call {
            callee: Box::new(runtime("call_handler_async")),
            arguments: vec![
                Argument::positional(name_expression(&method)),
                Argument::positional(name_expression("request")),
            ],
        };

        return Ok(Method {
            modifiers: vec![Modifier::Async],
            parameters,
            returns: Some(TypeUse::named(&names.result)),
            body: Some(vec![Statement::Return(Some(Expression::Await(Box::new(
                call,
            ))))]),
            ..Method::new(name)
        });
    }

    let awaitable = name_expression(&format!("{ABC_ALIAS}.Awaitable"));
    let is_awaitable = Expression::Call {
        callee: Box::new(name_expression("isinstance")),
        arguments: vec![
            Argument::positional(name_expression("result")),
            Argument::positional(awaitable),
        ],
    };
    let async_error = Expression::Call {
        callee: Box::new(runtime("async_handler_error")),
        arguments: vec![
            Argument::positional(name_expression(&method)),
            Argument::positional(name_expression("result")),
        ],
    };

    Ok(Method {
        parameters,
        returns: Some(TypeUse::named(&names.result)),
        body: Some(vec![
            Statement::Assign {
                target: name_expression("result"),
                value: Expression::Call {
                    callee: Box::new(name_expression(&method)),
                    arguments: vec![Argument::positional(name_expression("request"))],
                },
            },
            Statement::BlankLine,
            Statement::If {
                condition: is_awaitable,
                then: vec![Statement::Throw(async_error)],
                otherwise: Vec::new(),
            },
            Statement::BlankLine,
            Statement::Return(Some(name_expression("result"))),
        ]),
        ..Method::new(name)
    })
}

// Ninja reads one `str` parameter per placeholder, which it cannot refuse; the view leaves them
// to the boundary's raw decoding.
fn view(
    layout: &OperationTypesLayout,
    route: &RouteEntry,
    views: ViewsMode,
) -> Result<Method, TargetFailure> {
    let names = operation_names(layout, route.operation_id.as_str())?;
    let mut parameters = vec![typed_parameter(
        "request",
        TypeUse::named(&format!("{HTTP_ALIAS}.HttpRequest")),
    )];

    parameters.extend(route.segments.iter().filter_map(|segment| {
        segment.attribute.as_ref().map(|attribute| {
            parameter(
                &format!("{PATH_ARGUMENT_PREFIX}{attribute}"),
                Some(TypeUse::named("str")),
            )
        })
    }));

    let is_async = views == ViewsMode::Async;
    let served = Expression::Call {
        callee: Box::new(runtime(if is_async {
            "serve_operation_async"
        } else {
            "serve_operation"
        })),
        arguments: vec![
            Argument::positional(name_expression("request")),
            Argument::positional(name_expression(PLACEMENT_NAME)),
            Argument::positional(text_expression(route.operation_id.as_str())),
        ],
    };
    let returned = if is_async {
        Expression::Await(Box::new(served))
    } else {
        served
    };

    Ok(Method {
        modifiers: if is_async {
            vec![Modifier::Async]
        } else {
            Vec::new()
        },
        parameters,
        returns: Some(TypeUse::named(&format!("{HTTP_ALIAS}.HttpResponse"))),
        body: Some(vec![Statement::Return(Some(returned))]),
        ..Method::new(format!("{VIEW_PREFIX}{}", names.method))
    })
}

fn bind_function(input: &PlacementInput<'_>) -> Result<Method, TargetFailure> {
    let layout = input.layout;
    let hook_parameter =
        |name: &str, hook: &str| hook_factories_parameter(RUNTIME_ALIAS, name, hook);
    let runtime_type = |member: &str| TypeUse::named(&format!("{RUNTIME_ALIAS}.{member}"));
    let mapping_of = |member: &str| TypeUse::Named {
        name: format!("{ABC_ALIAS}.Mapping"),
        arguments: vec![TypeUse::named("str"), runtime_type(member)],
    };
    let mut parameters = vec![
        typed_parameter("api", TypeUse::named(&format!("{NINJA_ALIAS}.NinjaAPI"))),
        keyword_only_marker(),
        typed_parameter("prefix", TypeUse::named("str")),
        typed_parameter("handlers", TypeUse::named(&layout.handler_factories)),
        hook_parameter("authenticate", "AuthenticateHook"),
        hook_parameter("deciders", "DecideHook"),
        hook_parameter("scope_resolvers", "ResolveScopeHook"),
        optional_parameter(
            "idempotency_store",
            factory_of(
                RUNTIME_ALIAS,
                TypeUse::named(&format!("{HOOKS_ALIAS}.IdempotencyStore")),
            ),
        ),
        optional_parameter(
            "on_unexpected_error",
            factory_of(
                RUNTIME_ALIAS,
                TypeUse::named(&layout.unexpected_error_listener),
            ),
        ),
        optional_parameter("access", mapping_of("AccessSettings")),
        optional_parameter("responses", runtime_type("ResponsesMode")),
        optional_parameter("body_validation", TypeUse::named("bool")),
        optional_parameter("operations", mapping_of("OperationSettings")),
        optional_parameter("public_origin", TypeUse::named("str")),
    ];

    parameters.extend(input_rules_parameter(input));

    let settings = call_of_runtime(
        "RunSettings",
        vec![
            named_argument("responses", name_expression("responses")),
            named_argument("body_validation", name_expression("body_validation")),
            named_argument("operations", or_empty_mapping("operations")),
            named_argument("public_origin", name_expression("public_origin")),
        ],
    );
    let mut binding_arguments = vec![
        Argument::positional(name_expression(PLACEMENT_NAME)),
        Argument::positional(name_expression(&format!("_{CONTRACT_MODULE}.CONTRACT"))),
        Argument::positional(name_expression("api")),
        named_argument("prefix", name_expression("prefix")),
        named_argument("authenticate", or_empty_mapping("authenticate")),
        named_argument("deciders", or_empty_mapping("deciders")),
        named_argument("scope_resolvers", or_empty_mapping("scope_resolvers")),
        named_argument("idempotency_store", name_expression("idempotency_store")),
        named_argument(
            "on_unexpected_error",
            name_expression("on_unexpected_error"),
        ),
        named_argument("access", or_empty_mapping("access")),
        named_argument("settings", settings),
    ];

    binding_arguments.extend(input_rules_argument(input));

    let binding = Statement::Assign {
        target: name_expression("binding"),
        value: Expression::SplitCall {
            callee: Box::new(runtime("api_binding")),
            arguments: binding_arguments,
            split: CallSplit::Explode,
        },
    };
    let mut body = vec![binding, Statement::BlankLine];

    for route in input.routes {
        body.push(add_operation(input, route.operation_id.as_str())?);
    }

    body.push(Statement::BlankLine);
    body.push(Statement::Expression(Expression::Call {
        callee: Box::new(runtime("bind_api")),
        arguments: vec![Argument::positional(name_expression("binding"))],
    }));

    Ok(Method {
        doc: vec![BIND_DOC.to_owned()],
        parameters,
        returns: Some(TypeUse::named("None")),
        body: Some(body),
        ..Method::new(layout.bind_function.clone())
    })
}

// With `inputRules`, the keyword `bind_<api>()` takes the app's input rules through.
fn input_rules_parameter(input: &PlacementInput<'_>) -> Option<Parameter> {
    input.options.input_rules.then(|| {
        optional_parameter(
            "input_rules",
            TypeUse::named(&format!("{RUNTIME_ALIAS}.InputRules")),
        )
    })
}

// With `inputRules`, the rules `bind_<api>()` hands to `api_binding`.
fn input_rules_argument(input: &PlacementInput<'_>) -> Option<Argument> {
    input
        .options
        .input_rules
        .then(|| named_argument("input_rules", or_empty_mapping("input_rules")))
}

fn add_operation(
    input: &PlacementInput<'_>,
    operation_id: &str,
) -> Result<Statement, TargetFailure> {
    let names = operation_names(input.layout, operation_id)?;
    let proofs = input
        .proof_models
        .get(operation_id)
        .map(|model| format!("_{SCHEMAS_MODULE}.{model}"));

    operation_registration(
        RUNTIME_ALIAS,
        input.layout,
        operation_id,
        proofs.as_deref(),
        vec![name_expression(&format!("{VIEW_PREFIX}{}", names.method))],
        &format!("{CALL_PREFIX}{}", names.method),
    )
}
