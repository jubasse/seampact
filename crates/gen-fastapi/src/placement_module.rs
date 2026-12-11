//! The `fastapi` module of an api's package: `GENERATED_BY`, the api's placement (its contract
//! routes in registration order under the entry's `mount`, its contract exception base, the
//! run-time defaults, the boot check switches and the entry's framework routes), the
//! `<Api>HandlerFactories` the app fills with one `FastAPI` dependency per endpoints protocol, one
//! coroutine per operation calling its handler method, and `bind_<api>()`, which declares each
//! contract route on the api's router and hands it to the runtime.

use indexmap::IndexMap;
use seampact_code_model::{
    Argument, CallSplit, Declaration, Expression, Item, Member, Method, Modifier, Parameter,
    SourceFile, Statement, TypeUse, python_import_groups, python_local_imports,
};
use seampact_diagnostics::InternalError;
use seampact_family_python::{
    ABC_ALIAS, HOOKS_ALIAS, NATIVE_DOCS_FILE, OperationTypesLayout, PYDANTIC_MAJOR,
    PYDANTIC_PACKAGE, RUNTIME_VERSION, RouteEntry, TYPING_ALIAS, add_operation_call,
    class_declaration, credentials_types, field, frozen_keyword_dataclass, module_import,
    operation_types_arguments, parameter, tuple_literal, unexpected_error_listener,
};
use seampact_ir::ContractIr;
use seampact_target::{
    CompatibilityMatrix, FrameworkRouteAllowance, FrameworkRouteCheck, GenerateInput,
    PythonFrameworkSupport, PythonVersionUnit, TargetFailure,
};

use crate::options::FastApiOptions;
use crate::target::COMPATIBILITY_PACKAGE;

const RUNTIME_ALIAS: &str = "_runtime";
const RUNTIME_MODULE: &str = "seampact.fastapi.runtime";
const HOOKS_MODULE: &str = "seampact.hooks";
const DATACLASSES_ALIAS: &str = "_dataclasses";
const PATHLIB_ALIAS: &str = "_pathlib";
// Each operation's coroutine: no module alias starts so, whatever the operation's name.
const CALL_PREFIX: &str = "_call_";
const CONTRACT_MODULE: &str = "contract";
const SCHEMAS_MODULE: &str = "schemas";
const PLACEMENT_NAME: &str = "PLACEMENT";
const GENERATED_BY_NAME: &str = "GENERATED_BY";
const HANDLER_FACTORIES_DOC: &str =
    "The FastAPI dependency that builds each endpoints protocol's handlers; None fails the boot.";
const KEYWORD_ONLY_MARKER: &str = "*";

/// What the placement module reads.
pub(crate) struct PlacementInput<'run> {
    pub(crate) ir: &'run ContractIr,
    pub(crate) layout: &'run OperationTypesLayout,
    /// The `<Op>Proofs` class of the schemas module, for each operation whose body has proofs.
    pub(crate) proof_models: &'run IndexMap<String, String>,
    pub(crate) routes: &'run [RouteEntry],
    pub(crate) options: &'run FastApiOptions,
    pub(crate) generate: &'run GenerateInput<'run, seampact_family_python::PythonOptions>,
    pub(crate) matrix: &'run CompatibilityMatrix,
}

/// The `fastapi` module of `input`'s api.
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
        module_import(RUNTIME_MODULE, RUNTIME_ALIAS),
        module_import(HOOKS_MODULE, HOOKS_ALIAS),
    ];

    if input.options.switches.native_docs {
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
        Item::Script(vec![generated_by()]),
        Item::Script(vec![placement(input)]),
        Item::Declaration(handler_factories(layout)),
        Item::Declaration(unexpected_error_listener(
            ir.api.id.as_str(),
            HOOKS_ALIAS,
            layout,
        )),
    ];

    for operation_id in &operations {
        items.push(Item::Function(call_function(layout, operation_id)?));
    }

    items.push(Item::Function(bind_function(input)?));

    Ok(SourceFile {
        namespace: None,
        doc: vec![format!("The FastAPI placement of api '{}'.", ir.api.id)],
        import_groups: python_import_groups(&imports),
        items,
    })
}

fn operation_names<'layout>(
    layout: &'layout OperationTypesLayout,
    operation_id: &str,
) -> Result<&'layout seampact_family_python::OperationTypeNames, TargetFailure> {
    layout.operations.get(operation_id).ok_or_else(|| {
        InternalError::new(format!(
            "the layout names no types for operation '{operation_id}'"
        ))
        .into()
    })
}

fn typing_final() -> TypeUse {
    TypeUse::named(&format!("{TYPING_ALIAS}.Final"))
}

fn runtime(name: &str) -> Expression {
    Expression::Name(format!("{RUNTIME_ALIAS}.{name}"))
}

fn text(value: &str) -> Expression {
    Expression::StringLiteral(value.to_owned())
}

fn named(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}

fn runtime_call(name: &str, arguments: Vec<Argument>) -> Expression {
    Expression::SplitCall {
        callee: Box::new(runtime(name)),
        arguments,
        split: CallSplit::HugOrExplode,
    }
}

fn generated_by() -> Statement {
    Statement::Declare {
        name: GENERATED_BY_NAME.to_owned(),
        type_use: typing_final(),
        value: text(RUNTIME_VERSION),
    }
}

fn placement(input: &PlacementInput<'_>) -> Statement {
    let generate = input.generate;
    let boot = input.options.switches.boot_check;
    let defaults = input.options.defaults;
    let routes: Vec<Expression> = input.routes.iter().map(route_expression).collect();
    let mut arguments = vec![
        named("api", text(input.ir.api.id.as_str())),
        named(
            "generated_by",
            Expression::Name(GENERATED_BY_NAME.to_owned()),
        ),
        named("mount", text(generate.mount)),
        named("routes", Expression::TupleOnePerLine(routes)),
        named(
            "error_base",
            Expression::Name(input.layout.contract_error.clone()),
        ),
        named(
            "defaults",
            runtime_call(
                "TargetDefaults",
                vec![
                    named(
                        "responses",
                        runtime(&format!(
                            "ResponsesMode.{}",
                            defaults.responses.as_str().to_uppercase()
                        )),
                    ),
                    named(
                        "body_validation",
                        Expression::Boolean(defaults.body_validation),
                    ),
                    named(
                        "framework_etag",
                        runtime(&format!(
                            "FrameworkEtagMode.{}",
                            defaults.framework_etag.as_str().to_uppercase()
                        )),
                    ),
                    named("catch_all", Expression::Boolean(defaults.catch_all)),
                ],
            ),
        ),
        named(
            "boot_check",
            runtime_call(
                "BootCheckSwitches",
                vec![
                    named("enabled", Expression::Boolean(boot.enabled)),
                    named(
                        "framework_routes",
                        runtime(&format!(
                            "FrameworkRoutesCheck.{}",
                            boot.framework_routes.runtime_member()
                        )),
                    ),
                    named(
                        "hooks",
                        runtime(&format!("HooksCheck.{}", boot.hooks.runtime_member())),
                    ),
                ],
            ),
        ),
        named(
            "framework_routes",
            Expression::TupleOnePerLine(framework_routes(generate.framework_routes)),
        ),
        named(
            "frameworks",
            Expression::TupleOnePerLine(accepted_frameworks(input.matrix)),
        ),
        credentials_types(RUNTIME_ALIAS, input.layout),
    ];

    arguments.extend(framework_document(input));

    Statement::Declare {
        name: PLACEMENT_NAME.to_owned(),
        type_use: typing_final(),
        value: Expression::SplitCall {
            callee: Box::new(runtime("ApiPlacement")),
            arguments,
            split: CallSplit::Explode,
        },
    }
}

fn route_expression(route: &RouteEntry) -> Expression {
    let methods: Vec<&str> = route.methods.iter().map(String::as_str).collect();

    runtime_call(
        "OperationRoute",
        vec![
            Argument::positional(text(route.operation_id.as_str())),
            Argument::positional(text(&route.name)),
            Argument::positional(text(&route.path())),
            Argument::positional(tuple_literal(&methods)),
        ],
    )
}

fn framework_routes(check: &FrameworkRouteCheck) -> Vec<Expression> {
    let FrameworkRouteCheck::On { allowed, .. } = check else {
        return Vec::new();
    };

    allowed.iter().map(framework_route_rule).collect()
}

fn framework_route_rule(allowed: &FrameworkRouteAllowance) -> Expression {
    let method = allowed.method.as_deref().map_or(Expression::Null, text);

    runtime_call(
        "FrameworkRouteRule",
        vec![
            named("path", text(&allowed.path)),
            named("method", method),
            named("reason", text(&allowed.reason)),
        ],
    )
}

// The matrix row's frameworks (FastAPI by minor, Starlette by major), then Pydantic, which the
// generated models are written for.
fn accepted_frameworks(matrix: &CompatibilityMatrix) -> Vec<Expression> {
    let row = matrix
        .python_targets
        .iter()
        .find(|row| row.package == COMPATIBILITY_PACKAGE);
    let mut accepted: Vec<Expression> = row
        .into_iter()
        .flat_map(|row| std::iter::once(&row.framework).chain(row.companions.iter()))
        .map(framework_support)
        .collect();

    accepted.push(accepted_framework(
        PYDANTIC_PACKAGE,
        "MAJOR",
        &[PYDANTIC_MAJOR],
    ));

    accepted
}

fn framework_support(framework: &PythonFrameworkSupport) -> Expression {
    let unit = match framework.unit {
        PythonVersionUnit::Major => "MAJOR",
        PythonVersionUnit::Minor => "MINOR",
    };
    let tested: Vec<&str> = framework.tested.iter().map(String::as_str).collect();

    accepted_framework(&framework.package, unit, &tested)
}

fn accepted_framework(package: &str, unit: &str, accepted: &[&str]) -> Expression {
    runtime_call(
        "AcceptedFramework",
        vec![
            named("package", text(package)),
            named("unit", runtime(&format!("VersionUnit.{unit}"))),
            named("accepted", tuple_literal(accepted)),
        ],
    )
}

// `frameworkDocs: off` and `nativeDocs` are not written yet: the generate input does not carry
// the entry's `frameworkDocs` switch, so only `nativeDocs` is.
fn framework_document(input: &PlacementInput<'_>) -> Vec<Argument> {
    if !input.options.switches.native_docs {
        return Vec::new();
    }

    let file_path = Expression::Call {
        callee: Box::new(Expression::Member {
            target: Box::new(Expression::Call {
                callee: Box::new(Expression::Name(format!("{PATHLIB_ALIAS}.Path"))),
                arguments: vec![Argument::positional(Expression::Name(
                    "__file__".to_owned(),
                ))],
            }),
            name: "with_name".to_owned(),
        }),
        arguments: vec![Argument::positional(text(NATIVE_DOCS_FILE))],
    };

    vec![named(
        "native_docs",
        Expression::Call {
            callee: Box::new(runtime("read_native_docs")),
            arguments: vec![Argument::positional(file_path)],
        },
    )]
}

fn handler_factories(layout: &OperationTypesLayout) -> Declaration {
    let members: Vec<Member> = layout
        .endpoints_owners()
        .into_iter()
        .map(|(endpoints, attribute)| {
            field(
                attribute,
                TypeUse::Nullable(Box::new(factory_of(TypeUse::named(endpoints)))),
                None,
            )
        })
        .collect();

    class_declaration(
        &layout.handler_factories,
        HANDLER_FACTORIES_DOC.to_owned(),
        vec![frozen_keyword_dataclass()],
        Vec::new(),
        members,
    )
}

fn factory_of(produced: TypeUse) -> TypeUse {
    TypeUse::Named {
        name: format!("{RUNTIME_ALIAS}.Factory"),
        arguments: vec![produced],
    }
}

fn call_function(
    layout: &OperationTypesLayout,
    operation_id: &str,
) -> Result<Method, TargetFailure> {
    let names = operation_names(layout, operation_id)?;
    let call = Expression::Call {
        callee: Box::new(runtime("call_handler")),
        arguments: vec![
            Argument::positional(Expression::Name(format!("endpoints.{}", names.method))),
            Argument::positional(Expression::Name("request".to_owned())),
        ],
    };

    Ok(Method {
        modifiers: vec![Modifier::Async],
        parameters: vec![
            typed_parameter("endpoints", TypeUse::named(&names.endpoints)),
            typed_parameter("request", TypeUse::named(&names.request)),
        ],
        returns: Some(TypeUse::named(&names.result)),
        body: Some(vec![Statement::Return(Some(Expression::Await(Box::new(
            call,
        ))))]),
        ..Method::new(format!("{CALL_PREFIX}{}", names.method))
    })
}

fn typed_parameter(name: &str, type_use: TypeUse) -> Parameter {
    parameter(name, Some(type_use))
}

fn defaulted_none(name: &str, type_use: TypeUse) -> Parameter {
    Parameter {
        default: Some(Expression::Null),
        ..typed_parameter(name, TypeUse::Nullable(Box::new(type_use)))
    }
}

fn hook_factories(name: &str, hook: &str) -> Parameter {
    let mapping = TypeUse::Named {
        name: format!("{ABC_ALIAS}.Mapping"),
        arguments: vec![
            TypeUse::named("str"),
            factory_of(TypeUse::named(&format!("{HOOKS_ALIAS}.{hook}"))),
        ],
    };

    defaulted_none(name, mapping)
}

fn bind_function(input: &PlacementInput<'_>) -> Result<Method, TargetFailure> {
    let layout = input.layout;
    let parameters = vec![
        typed_parameter(
            "target",
            TypeUse::named(&format!("{RUNTIME_ALIAS}.BindTarget")),
        ),
        parameter(KEYWORD_ONLY_MARKER, None),
        typed_parameter("handlers", TypeUse::named(&layout.handler_factories)),
        defaulted_none("app", TypeUse::named(&format!("{RUNTIME_ALIAS}.App"))),
        hook_factories("authenticate", "AuthenticateHook"),
        hook_factories("deciders", "DecideHook"),
        hook_factories("scope_resolvers", "ResolveScopeHook"),
        defaulted_none(
            "idempotency_store",
            factory_of(TypeUse::named(&format!("{HOOKS_ALIAS}.IdempotencyStore"))),
        ),
        defaulted_none(
            "on_unexpected_error",
            factory_of(TypeUse::named(&layout.unexpected_error_listener)),
        ),
        defaulted_none(
            "responses",
            TypeUse::named(&format!("{RUNTIME_ALIAS}.ResponsesMode")),
        ),
        defaulted_none("body_validation", TypeUse::named("bool")),
        defaulted_none(
            "operations",
            TypeUse::Named {
                name: format!("{ABC_ALIAS}.Mapping"),
                arguments: vec![
                    TypeUse::named("str"),
                    TypeUse::named(&format!("{RUNTIME_ALIAS}.OperationSettings")),
                ],
            },
        ),
        defaulted_none("public_origin", TypeUse::named("str")),
    ];
    let hooks = runtime_call(
        "HookFactories",
        vec![
            named("authenticate", or_empty("authenticate")),
            named("deciders", or_empty("deciders")),
            named("scope_resolvers", or_empty("scope_resolvers")),
            named("idempotency_store", name_of("idempotency_store")),
            named("on_unexpected_error", name_of("on_unexpected_error")),
        ],
    );
    let settings = runtime_call(
        "RunSettings",
        vec![
            named("responses", name_of("responses")),
            named("body_validation", name_of("body_validation")),
            named("operations", or_empty("operations")),
            named("public_origin", name_of("public_origin")),
        ],
    );
    let binding = Statement::Assign {
        target: name_of("binding"),
        value: Expression::SplitCall {
            callee: Box::new(runtime("api_binding")),
            arguments: vec![
                Argument::positional(name_of(PLACEMENT_NAME)),
                Argument::positional(Expression::Name(format!("_{CONTRACT_MODULE}.CONTRACT"))),
                Argument::positional(name_of("target")),
                named("app", name_of("app")),
                named("hooks", hooks),
                named("settings", settings),
            ],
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
        arguments: vec![Argument::positional(name_of("binding"))],
    }));

    Ok(Method {
        doc: vec![format!(
            "Places api '{}' in the app; call it last, after its own middleware and exception handlers.",
            input.ir.api.id
        )],
        parameters,
        returns: Some(TypeUse::named("None")),
        body: Some(body),
        ..Method::new(layout.bind_function.clone())
    })
}

fn name_of(name: &str) -> Expression {
    Expression::Name(name.to_owned())
}

// `name or {}`.
fn or_empty(name: &str) -> Expression {
    Expression::Name(format!("{name} or {{}}"))
}

// One `add_operation` call, split as ruff splits it.
fn add_operation(
    input: &PlacementInput<'_>,
    operation_id: &str,
) -> Result<Statement, TargetFailure> {
    let names = operation_names(input.layout, operation_id)?;
    let proofs = input
        .proof_models
        .get(operation_id)
        .map(|model| format!("_{SCHEMAS_MODULE}.{model}"));
    let types = operation_types_arguments(input.layout, operation_id, proofs.as_deref())?;
    let arguments = vec![
        Argument::positional(name_of("binding")),
        Argument::positional(text(operation_id)),
        Argument::positional(Expression::Name(format!(
            "handlers.{}",
            names.owner_attribute
        ))),
        Argument::positional(Expression::Name(format!("{CALL_PREFIX}{}", names.method))),
    ];

    Ok(add_operation_call(RUNTIME_ALIAS, arguments, types))
}
