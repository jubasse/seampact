//! The `fastapi` module of an api's package: `GENERATED_BY`, the api's placement (its contract
//! routes in registration order under the entry's `mount`, its contract exception base, the
//! run-time defaults, the boot check switches and the entry's framework routes), the
//! `<Api>HandlerFactories` the app fills with one `FastAPI` dependency per endpoints protocol, one
//! coroutine per operation calling its handler method, and `bind_<api>()`, which declares each
//! contract route on the api's router and hands it to the runtime.

use indexmap::IndexMap;
use seampact_code_model::{
    Argument, CallSplit, Expression, Item, Method, Modifier, Parameter, SourceFile, Statement,
    TypeUse, python_import_groups, python_local_imports,
};
use seampact_diagnostics::InternalError;
use seampact_family_python::{
    ABC_ALIAS, GENERATED_BY_NAME, HOOKS_ALIAS, NATIVE_DOCS_FILE, OperationTypeNames,
    OperationTypesLayout, PLACEMENT_NAME, PYDANTIC_MAJOR, PYDANTIC_PACKAGE, PythonOptions,
    RouteEntry, TYPING_ALIAS, credentials_types, factory_of, generated_by_statement,
    handler_factories_declaration, hook_factories_parameter, keyword_only_marker, module_import,
    name_expression, named_argument, operation_registration, optional_parameter, or_empty_mapping,
    runtime_call, runtime_name, text_expression, tuple_literal, typed_parameter,
    typing_final_declaration, unexpected_error_listener,
};
use seampact_ir::ContractIr;
use seampact_target::{
    CompatibilityMatrix, FrameworkDocs, FrameworkRouteAllowance, FrameworkRouteCheck,
    GENERATOR_VERSION, GenerateInput, PythonFrameworkSupport, PythonVersionUnit, TargetFailure,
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
const HANDLER_FACTORIES_DOC: &str =
    "The FastAPI dependency that builds each endpoints protocol's handlers; None fails the boot.";

/// What the placement module reads.
pub(crate) struct PlacementInput<'run> {
    pub(crate) ir: &'run ContractIr,
    pub(crate) layout: &'run OperationTypesLayout,
    /// The `<Op>Proofs` class of the schemas module, for each operation whose body has proofs.
    pub(crate) proof_models: &'run IndexMap<String, String>,
    pub(crate) routes: &'run [RouteEntry],
    pub(crate) options: &'run FastApiOptions,
    pub(crate) generate: &'run GenerateInput<'run, PythonOptions>,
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
    let boot = input.options.switches.boot_check;
    let defaults = input.options.defaults;
    let routes: Vec<Expression> = input.routes.iter().map(route_expression).collect();
    let mut arguments = vec![
        named_argument("api", text_expression(input.ir.api.id.as_str())),
        named_argument("generated_by", name_expression(GENERATED_BY_NAME)),
        named_argument("mount", text_expression(input.generate.mount)),
        named_argument("routes", Expression::TupleOnePerLine(routes)),
        named_argument("error_base", name_expression(&input.layout.contract_error)),
        named_argument(
            "defaults",
            call_of_runtime(
                "TargetDefaults",
                vec![
                    named_argument(
                        "responses",
                        runtime(&format!(
                            "ResponsesMode.{}",
                            defaults.responses.as_str().to_uppercase()
                        )),
                    ),
                    named_argument(
                        "body_validation",
                        Expression::Boolean(defaults.body_validation),
                    ),
                    named_argument(
                        "framework_etag",
                        runtime(&format!(
                            "FrameworkEtagMode.{}",
                            defaults.framework_etag.as_str().to_uppercase()
                        )),
                    ),
                    named_argument("catch_all", Expression::Boolean(defaults.catch_all)),
                ],
            ),
        ),
        named_argument(
            "boot_check",
            call_of_runtime(
                "BootCheckSwitches",
                vec![
                    named_argument("enabled", Expression::Boolean(boot.enabled)),
                    named_argument(
                        "framework_routes",
                        runtime(&format!(
                            "FrameworkRoutesCheck.{}",
                            boot.framework_routes.runtime_member()
                        )),
                    ),
                    named_argument(
                        "hooks",
                        runtime(&format!("HooksCheck.{}", boot.hooks.runtime_member())),
                    ),
                ],
            ),
        ),
        named_argument(
            "framework_routes",
            Expression::TupleOnePerLine(framework_routes(input.generate.framework_routes)),
        ),
        named_argument(
            "frameworks",
            Expression::TupleOnePerLine(accepted_frameworks(
                input.matrix,
                input.generate.allow_untested,
            )),
        ),
        credentials_types(RUNTIME_ALIAS, input.layout),
    ];

    arguments.extend(framework_docs_argument(input));
    arguments.extend(native_docs_argument(input));

    typing_final_declaration(
        PLACEMENT_NAME,
        Expression::SplitCall {
            callee: Box::new(runtime("ApiPlacement")),
            arguments,
            split: CallSplit::Explode,
        },
    )
}

fn route_expression(route: &RouteEntry) -> Expression {
    let methods: Vec<&str> = route.methods.iter().map(String::as_str).collect();

    call_of_runtime(
        "OperationRoute",
        vec![
            Argument::positional(text_expression(route.operation_id.as_str())),
            Argument::positional(text_expression(&route.name)),
            Argument::positional(text_expression(&route.path())),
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
    let method = allowed
        .method
        .as_deref()
        .map_or(Expression::Null, text_expression);

    call_of_runtime(
        "FrameworkRouteRule",
        vec![
            named_argument("path", text_expression(&allowed.path)),
            named_argument("method", method),
            named_argument("reason", text_expression(&allowed.reason)),
        ],
    )
}

// The matrix row's frameworks (FastAPI by minor, Starlette by major), then Pydantic, which the
// generated models are written for.
fn accepted_frameworks(matrix: &CompatibilityMatrix, allow_untested: &[String]) -> Vec<Expression> {
    let row = matrix
        .python_targets
        .iter()
        .find(|row| row.package == COMPATIBILITY_PACKAGE);
    let mut accepted: Vec<Expression> = row
        .into_iter()
        .flat_map(|row| std::iter::once(&row.framework).chain(row.companions.iter()))
        .map(|framework| framework_support(framework, allow_untested))
        .collect();

    accepted.push(accepted_framework(
        PYDANTIC_PACKAGE,
        "MAJOR",
        &[PYDANTIC_MAJOR],
    ));

    accepted
}

fn framework_support(framework: &PythonFrameworkSupport, allow_untested: &[String]) -> Expression {
    let unit = match framework.unit {
        PythonVersionUnit::Major => "MAJOR",
        PythonVersionUnit::Minor => "MINOR",
    };
    let accepted = framework.accepted_units(allow_untested);
    let accepted: Vec<&str> = accepted.iter().map(String::as_str).collect();

    accepted_framework(&framework.package, unit, &accepted)
}

fn accepted_framework(package: &str, unit: &str, accepted: &[&str]) -> Expression {
    call_of_runtime(
        "AcceptedFramework",
        vec![
            named_argument("package", text_expression(package)),
            named_argument("unit", runtime(&format!("VersionUnit.{unit}"))),
            named_argument("accepted", tuple_literal(accepted)),
        ],
    )
}

// Under `frameworkDocs: off`, the switch that turns FastAPI's own document off.
fn framework_docs_argument(input: &PlacementInput<'_>) -> Option<Argument> {
    match input.generate.framework_docs {
        FrameworkDocs::Keep => None,
        FrameworkDocs::Off => Some(named_argument(
            "framework_docs",
            runtime("FrameworkDocs.OFF"),
        )),
    }
}

// With `nativeDocs`, seampact's operation objects for FastAPI's document, read from the
// generated file.
fn native_docs_argument(input: &PlacementInput<'_>) -> Option<Argument> {
    if !input.options.switches.native_docs {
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

fn call_function(
    layout: &OperationTypesLayout,
    operation_id: &str,
) -> Result<Method, TargetFailure> {
    let names = operation_names(layout, operation_id)?;
    let call = Expression::Call {
        callee: Box::new(runtime("call_handler")),
        arguments: vec![
            Argument::positional(name_expression(&format!("endpoints.{}", names.method))),
            Argument::positional(name_expression("request")),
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

fn bind_function(input: &PlacementInput<'_>) -> Result<Method, TargetFailure> {
    let layout = input.layout;
    let hook_parameter =
        |name: &str, hook: &str| hook_factories_parameter(RUNTIME_ALIAS, name, hook);
    let runtime_type = |member: &str| TypeUse::named(&format!("{RUNTIME_ALIAS}.{member}"));
    let mut parameters = vec![
        typed_parameter("target", runtime_type("BindTarget")),
        keyword_only_marker(),
        typed_parameter("handlers", TypeUse::named(&layout.handler_factories)),
        optional_parameter("app", runtime_type("App")),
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
        optional_parameter("responses", runtime_type("ResponsesMode")),
        optional_parameter("body_validation", TypeUse::named("bool")),
        optional_parameter(
            "operations",
            TypeUse::Named {
                name: format!("{ABC_ALIAS}.Mapping"),
                arguments: vec![TypeUse::named("str"), runtime_type("OperationSettings")],
            },
        ),
        optional_parameter("public_origin", TypeUse::named("str")),
    ];

    parameters.extend(input_rules_parameter(input));

    let hooks = call_of_runtime(
        "HookFactories",
        vec![
            named_argument("authenticate", or_empty_mapping("authenticate")),
            named_argument("deciders", or_empty_mapping("deciders")),
            named_argument("scope_resolvers", or_empty_mapping("scope_resolvers")),
            named_argument("idempotency_store", name_expression("idempotency_store")),
            named_argument(
                "on_unexpected_error",
                name_expression("on_unexpected_error"),
            ),
        ],
    );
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
        Argument::positional(name_expression("target")),
        named_argument("app", name_expression("app")),
        named_argument("hooks", hooks),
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
        Vec::new(),
        &format!("{CALL_PREFIX}{}", names.method),
    )
}
