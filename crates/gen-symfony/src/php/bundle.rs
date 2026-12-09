//! The api's bundle, which the app lists in `config/bundles.php` (`BundleFiles.php`, `bundle`):
//! its configuration under `seampact_<api>` (`responses`, `body_validation`,
//! `public_origin` and `operations.<operationId>.responses`, all scalar nodes, defaulting to the
//! target options, a literal outside its values failing the container build), its services under
//! `seampact.<api>.<role>` ids, the autoconfiguration tags of the hook interfaces, the compiler
//! passes that point each endpoints interface at the one service implementing it and run the boot
//! check, and the worker refusal of its `boot()`.

use seampact_code_model::{
    Argument, ArrayEntry, ArrayLayout, BinaryOperator, Closure, ClosureBody, Declaration,
    Expression, Field, InterpolatedPart, Member, Method, Modifier, PHP, Parameter, PhpClassFile,
    Statement, TypeUse, Visibility, call_on, class_declaration, class_members, doc_lines, dumped,
    exported, function_call, index_of, instance, method, parameter, public_constant, self_constant,
    static_call, static_member, variable,
};
use seampact_family_php::BootCheckSwitches;
use seampact_ir::ContractIr;
use seampact_plan::target_options::ResponsesMode;
use seampact_target::TargetFailure;

use crate::convention::ClassRole;
use crate::php::names::{PlacedOperation, SymfonyNames};
use crate::php::syntax::{
    chained, class_name_of, inline, private_constant, service_set, string_type,
};

const PACKAGE_NAMESPACE: &str = "Symfony\\Component\\DependencyInjection\\Loader\\Configurator";
const CONFIGURATOR_FUNCTIONS: [&str; 4] = ["param", "service", "tagged_iterator", "tagged_locator"];
const ABSTRACT_BUNDLE: &str = "Symfony\\Component\\HttpKernel\\Bundle\\AbstractBundle";
const DEFINITION_CONFIGURATOR: &str =
    "Symfony\\Component\\Config\\Definition\\Configurator\\DefinitionConfigurator";
const INVALID_CONFIGURATION: &str =
    "Symfony\\Component\\Config\\Definition\\Exception\\InvalidConfigurationException";
const CONTAINER_CONFIGURATOR: &str =
    "Symfony\\Component\\DependencyInjection\\Loader\\Configurator\\ContainerConfigurator";
const CONTAINER_BUILDER: &str = "Symfony\\Component\\DependencyInjection\\ContainerBuilder";
const PASS_CONFIG: &str = "Symfony\\Component\\DependencyInjection\\Compiler\\PassConfig";

/// The bundle's constants naming the id of each service it registers, and the role ending the id.
const SERVICE_ROLES: [(&str, &str); 7] = [
    ("ROUTE_LOADER_SERVICE", "route_loader"),
    ("INPUT_RESOLVER_SERVICE", "input_resolver"),
    ("SETTINGS_SERVICE", "settings"),
    ("HOOKS_SERVICE", "hooks"),
    ("BOUNDARY_SERVICE", "boundary"),
    ("HOOK_CHECK_WARMER_SERVICE", "hook_check_warmer"),
    ("ROUTE_CHECK_SERVICE", "route_check"),
];

/// What the bundle is built from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BundleInput<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The names of the api's classes.
    pub names: &'run SymfonyNames,
    /// The kept operations.
    pub operations: &'run [PlacedOperation<'run>],
    /// What a reply outside the contract does.
    pub responses: ResponsesMode,
    /// Whether the JSON success replies are validated.
    pub body_validation: bool,
    /// The boot check's switches, `None` when it is off.
    pub boot_check: Option<BootCheckSwitches>,
    /// The controllers of a framework's own routes the boot check accepts, none for a target
    /// that adds no framework route.
    pub framework_route_controllers: &'run [&'static str],
}

/// The bundle class and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
pub(crate) fn bundle_declaration(
    input: &BundleInput<'_>,
    flavour_statements: impl FnOnce(&mut PhpClassFile) -> Result<Vec<Statement>, TargetFailure>,
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let names = input.names;
    let mut file = PhpClassFile::new(&PHP, names.class_of(ClassRole::Bundle)?);
    let alias = names.configuration_alias();
    let api_id = input.ir.api.id.as_str();
    let hooks = file.name(&names.runtime("Hooks")?);
    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines(&format!(
            "The contract's api '{}' in a Symfony app, configured under '{alias}'.",
            names.api_key()
        )),
        vec![Modifier::Final],
    );

    declaration.extends = vec![TypeUse::named(&file.type_name(ABSTRACT_BUNDLE))];

    let operation_ids = input
        .operations
        .iter()
        .map(|placed| ArrayEntry::listed(dumped(placed.operation.id.as_str())))
        .collect();
    let mut constants = vec![private_constant(
        "OPERATION_IDS",
        "@var list<string>",
        Expression::Array {
            layout: ArrayLayout::Wrapped,
            entries: operation_ids,
        },
    )];

    for (constant, role) in SERVICE_ROLES {
        constants.push(public_constant(
            constant,
            Vec::new(),
            dumped(&format!("seampact.{api_id}.{role}")),
        ));
    }

    constants.push(public_constant(
        "IDEMPOTENCY_STORE_SERVICE",
        doc_lines("The service id the app aliases to the idempotency store of this api."),
        Expression::Concat(vec![
            static_member(&hooks, "TAG_PREFIX"),
            dumped(api_id),
            static_member(&hooks, "IDEMPOTENCY_STORE_SUFFIX"),
        ]),
    ));
    constants.push(private_constant("API", "", dumped(api_id)));

    let extension_alias = Member::Field(Field {
        name: "extensionAlias".to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: Some(Visibility::Protected),
        modifiers: Vec::new(),
        type_use: Some(string_type()),
        default: Some(dumped(&alias)),
    });
    let methods = vec![
        configure_method(input, &mut file, &alias),
        load_extension_method(input, &mut file, &hooks, flavour_statements)?,
        build_method(input, &mut file)?,
        boot_method(input, &mut file)?,
    ];
    let mut members = class_members(constants, Vec::new());

    members.push(extension_alias);
    members.extend(methods.into_iter().map(Member::Method));
    declaration.members = members;

    for function in CONFIGURATOR_FUNCTIONS {
        file.use_function(&format!("{PACKAGE_NAMESPACE}\\{function}"));
    }

    Ok((file, declaration))
}

fn scalar_node(name: &str) -> Expression {
    call_on(variable("children"), "scalarNode", vec![dumped(name)])
}

#[expect(
    clippy::too_many_lines,
    reason = "one straight-line tree of a single PHP method, no branch to split"
)]
fn configure_method(input: &BundleInput<'_>, file: &mut PhpClassFile, alias: &str) -> Method {
    let invalid = file.name(INVALID_CONFIGURATION);
    let definition_type = file.type_name(DEFINITION_CONFIGURATOR);
    let operation_ids = self_constant("OPERATION_IDS");
    let undeclared = function_call(
        "array_diff",
        vec![
            function_call("array_keys", vec![variable("operations")]),
            operation_ids.clone(),
        ],
    );
    let operations_parameter = || {
        vec![Parameter {
            type_use: Some(TypeUse::named("array")),
            ..parameter("operations", None)
        }]
    };
    let if_true = Expression::Closure(Box::new(Closure {
        modifiers: vec![Modifier::Static],
        parameters: operations_parameter(),
        returns: Some(TypeUse::named("bool")),
        body: ClosureBody::Value(Expression::Binary {
            left: Box::new(undeclared.clone()),
            operator: BinaryOperator::NotEqual,
            right: Box::new(Expression::List(Vec::new())),
        }),
    }));
    let separator = || Expression::Interpolated(vec![InterpolatedPart::Text("', '".to_owned())]);
    let message = Expression::Concat(vec![
        Expression::Interpolated(vec![
            InterpolatedPart::Text(format!(
                "The bundle configuration key {alias}.operations names '"
            )),
            InterpolatedPart::Embedded(variable("unknown")),
            InterpolatedPart::Text("', not an operation of the api; it takes '".to_owned()),
        ]),
        function_call("implode", vec![separator(), operation_ids.clone()]),
        Expression::Interpolated(vec![InterpolatedPart::Text("'.".to_owned())]),
    ]);
    let then = Expression::Closure(Box::new(Closure {
        modifiers: vec![Modifier::Static],
        parameters: operations_parameter(),
        returns: Some(TypeUse::named("never")),
        body: ClosureBody::Statements(vec![
            Statement::Assign {
                target: variable("unknown"),
                value: function_call("implode", vec![separator(), undeclared]),
            },
            Statement::Throw(instance(&invalid, vec![Argument::positional(message)])),
        ]),
    }));
    let chain = [
        ("useAttributeAsKey", vec![dumped("operationId")]),
        ("validate", Vec::new()),
        ("ifTrue", vec![if_true]),
        ("then", vec![then]),
        ("end", Vec::new()),
        ("arrayPrototype", Vec::new()),
        ("children", Vec::new()),
        ("scalarNode", vec![dumped("responses")]),
    ]
    .into_iter()
    .fold(
        call_on(
            variable("children"),
            "arrayNode",
            vec![dumped("operations")],
        ),
        |target, (name, arguments)| call_on(target, name, arguments),
    );

    method(
        "configure",
        Visibility::Public,
        Vec::new(),
        vec![parameter("definition", Some(TypeUse::named(&definition_type)))],
        Some(TypeUse::named("void")),
        Some(vec![
            Statement::Comment(
                "Scalar nodes only, so an %env()% placeholder is never refused here; loadExtension checks each literal."
                    .to_owned(),
            ),
            Statement::Assign {
                target: variable("children"),
                value: call_on(
                    call_on(variable("definition"), "rootNode", Vec::new()),
                    "children",
                    Vec::new(),
                ),
            },
            Statement::Expression(call_on(
                scalar_node("responses"),
                "defaultValue",
                vec![dumped(input.responses.as_str())],
            )),
            Statement::Expression(call_on(
                scalar_node("body_validation"),
                "defaultValue",
                vec![Expression::Boolean(input.body_validation)],
            )),
            Statement::Expression(scalar_node("public_origin")),
            Statement::Comment(
                "An operation id the api does not declare, such as a typo, fails the container build."
                    .to_owned(),
            ),
            Statement::Expression(chain),
        ]),
    )
}

// The controllers as `var_export` writes the list.
fn framework_controllers(controllers: &[&str]) -> Expression {
    Expression::Array {
        layout: ArrayLayout::Exported,
        entries: controllers
            .iter()
            .map(|controller| ArrayEntry::listed(exported(controller)))
            .collect(),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one straight-line tree of a single PHP method, no branch to split"
)]
fn load_extension_method(
    input: &BundleInput<'_>,
    file: &mut PhpClassFile,
    hooks: &str,
    flavour_statements: impl FnOnce(&mut PhpClassFile) -> Result<Vec<Statement>, TargetFailure>,
) -> Result<Method, TargetFailure> {
    let names = input.names;
    let invalid = file.name(INVALID_CONFIGURATION);
    let settings = class_name_of(file, names.class_of(ClassRole::Settings)?);
    let settings_name = file.name(names.class_of(ClassRole::Settings)?);
    let route_loader = class_name_of(file, names.class_of(ClassRole::RouteLoader)?);
    let route_loader_name = file.name(names.class_of(ClassRole::RouteLoader)?);
    let resolver = class_name_of(file, names.class_of(ClassRole::InputResolver)?);
    let resolver_name = file.name(names.class_of(ClassRole::InputResolver)?);
    let boundary = class_name_of(file, names.class_of(ClassRole::Boundary)?);
    let contract = class_name_of(file, names.class_of(ClassRole::Contract)?);
    let access_name = file.name(names.class_of(ClassRole::Access)?);
    let listener = class_name_of(file, names.class_of(ClassRole::UnexpectedErrorListener)?);
    let decider = class_name_of(file, names.class_of(ClassRole::Decider)?);
    let scope_resolver = class_name_of(file, names.class_of(ClassRole::ScopeResolver)?);
    let input_rules = names
        .input_rules()
        .map(|class_name| class_name_of(file, class_name));
    let contract_settings = file.name(&names.runtime("ContractSettings")?);
    let matcher = file.name(&names.runtime("KindRequestMatcher")?);
    let boot_check_pass = file.name(&names.runtime("BootCheckPass")?);
    let container_type = file.type_name(CONTAINER_CONFIGURATOR);
    let builder_type = file.type_name(CONTAINER_BUILDER);
    let service_constant = |constant: &str| self_constant(constant);
    let tag = |suffix: &str| {
        static_call(
            hooks,
            "tag",
            vec![self_constant("API"), static_member(hooks, suffix)],
        )
    };
    let config = |key: &str| Expression::Coalesce {
        value: Box::new(index_of(variable("config"), key)),
        fallback: Box::new(Expression::Null),
    };
    let service = |argument: Expression| function_call("service", vec![argument]);
    let service_of = |constant: &str| service(self_constant(constant));
    let tagged = |function: &str, suffix: &str| function_call(function, vec![tag(suffix)]);
    let input_rules_argument = input_rules
        .as_ref()
        .map(|_| ArrayEntry::listed(tagged("tagged_iterator", "INPUT_RULES_TAG_SUFFIX")));

    let mut body = vec![
        Statement::Assign {
            target: variable("refusals"),
            value: static_call(
                &settings_name,
                "literalRefusals",
                vec![variable("config"), variable("builder")],
            ),
        },
        Statement::If {
            condition: Expression::Binary {
                left: Box::new(variable("refusals")),
                operator: BinaryOperator::NotEqual,
                right: Box::new(Expression::List(Vec::new())),
            },
            then: vec![Statement::Throw(instance(
                &invalid,
                vec![Argument::positional(function_call(
                    "implode",
                    vec![
                        Expression::Interpolated(vec![InterpolatedPart::Text("\n".to_owned())]),
                        variable("refusals"),
                    ],
                ))],
            ))],
            otherwise: Vec::new(),
        },
        Statement::BlankLine,
        Statement::Assign {
            target: variable("services"),
            value: call_on(variable("container"), "services", Vec::new()),
        },
        Statement::Expression(chained(
            service_set(service_constant("ROUTE_LOADER_SERVICE"), route_loader),
            vec![("tag", vec![dumped("routing.loader")])],
        )),
        Statement::Expression(chained(
            service_set(service_constant("INPUT_RESOLVER_SERVICE"), resolver),
            vec![(
                "tag",
                vec![
                    dumped("controller.argument_value_resolver"),
                    inline(vec![ArrayEntry::keyed(
                        dumped("priority"),
                        static_member(&resolver_name, "PRIORITY"),
                    )]),
                ],
            )],
        )),
        Statement::Expression(chained(
            service_set(service_constant("SETTINGS_SERVICE"), settings),
            vec![(
                "args",
                vec![Expression::Array {
                    layout: ArrayLayout::OnePerLine,
                    entries: vec![
                        ArrayEntry::keyed(exported("$responses"), config("responses")),
                        ArrayEntry::keyed(exported("$bodyValidation"), config("body_validation")),
                        ArrayEntry::keyed(
                            exported("$operations"),
                            Expression::Coalesce {
                                value: Box::new(index_of(variable("config"), "operations")),
                                fallback: Box::new(Expression::List(Vec::new())),
                            },
                        ),
                        ArrayEntry::keyed(
                            static_member(&contract_settings, "PUBLIC_ORIGIN_ARGUMENT"),
                            config("public_origin"),
                        ),
                    ],
                }],
            )],
        )),
        Statement::Expression(chained(
            service_set(
                service_constant("HOOKS_SERVICE"),
                class_name_of(file, &names.runtime("Hooks")?),
            ),
            vec![(
                "args",
                vec![Expression::Array {
                    layout: ArrayLayout::OnePerLine,
                    entries: [
                        ArrayEntry::listed(function_call(
                            "tagged_locator",
                            vec![
                                tag("AUTHENTICATE_TAG_SUFFIX"),
                                static_member(hooks, "HOOK_ATTRIBUTE"),
                            ],
                        )),
                        ArrayEntry::listed(tagged("tagged_iterator", "DECIDERS_TAG_SUFFIX")),
                        ArrayEntry::listed(tagged("tagged_iterator", "SCOPE_RESOLVERS_TAG_SUFFIX")),
                        ArrayEntry::listed(call_on(service(listener), "nullOnInvalid", Vec::new())),
                        ArrayEntry::listed(service(dumped("logger"))),
                        ArrayEntry::listed(call_on(
                            service_of("IDEMPOTENCY_STORE_SERVICE"),
                            "nullOnInvalid",
                            Vec::new(),
                        )),
                        ArrayEntry::listed(function_call("param", vec![dumped("kernel.debug")])),
                    ]
                    .into_iter()
                    .chain(input_rules_argument)
                    .collect(),
                }],
            )],
        )),
        Statement::Expression(chained(
            service_set(service_constant("BOUNDARY_SERVICE"), boundary),
            vec![
                (
                    "args",
                    vec![Expression::Array {
                        layout: ArrayLayout::Inline,
                        entries: vec![
                            ArrayEntry::listed(service_of("HOOKS_SERVICE")),
                            ArrayEntry::listed(service_of("SETTINGS_SERVICE")),
                            ArrayEntry::listed(service(dumped("validator"))),
                        ],
                    }],
                ),
                ("tag", vec![dumped("kernel.event_subscriber")]),
                (
                    "tag",
                    vec![
                        static_member(&boot_check_pass, "BOUNDARY_TAG"),
                        inline(vec![ArrayEntry::keyed(
                            static_member(&boot_check_pass, "CONTRACT_ATTRIBUTE"),
                            contract.clone(),
                        )]),
                    ],
                ),
            ],
        )),
        Statement::ForEach {
            collection: static_member(&access_name, "KINDS"),
            value: "kind".to_owned(),
            body: vec![Statement::Expression(chained(
                service_set(
                    static_call(
                        &matcher,
                        "serviceId",
                        vec![self_constant("API"), variable("kind")],
                    ),
                    Expression::StaticMember {
                        class: matcher.clone(),
                        name: "class".to_owned(),
                    },
                ),
                vec![(
                    "args",
                    vec![Expression::Array {
                        layout: ArrayLayout::Inline,
                        entries: vec![
                            ArrayEntry::listed(contract.clone()),
                            ArrayEntry::listed(static_member(&access_name, "ROUTES")),
                            ArrayEntry::listed(variable("kind")),
                        ],
                    }],
                )],
            ))],
        },
    ];

    let mut autoconfigured = vec![
        (decider, "DECIDERS_TAG_SUFFIX"),
        (scope_resolver, "SCOPE_RESOLVERS_TAG_SUFFIX"),
    ];

    if let Some(interface) = input_rules.clone() {
        autoconfigured.push((interface, "INPUT_RULES_TAG_SUFFIX"));
    }

    for (interface, suffix) in autoconfigured {
        body.push(Statement::Expression(chained(
            call_on(
                variable("builder"),
                "registerForAutoconfiguration",
                vec![interface],
            ),
            vec![("addTag", vec![tag(suffix)])],
        )));
    }

    for (_, classes) in names.layout.identities() {
        let hook = class_name_of(file, &classes.hook);

        body.push(Statement::Expression(chained(
            call_on(
                variable("builder"),
                "registerForAutoconfiguration",
                vec![hook.clone()],
            ),
            vec![(
                "addTag",
                vec![
                    tag("AUTHENTICATE_TAG_SUFFIX"),
                    inline(vec![ArrayEntry::keyed(
                        static_member(hooks, "HOOK_ATTRIBUTE"),
                        hook,
                    )]),
                ],
            )],
        )));
    }

    if let Some(switches) = input.boot_check {
        let route_check = class_name_of(file, &names.runtime("RouteCheck")?);

        // The warmer also checks the input rules, which no switch of the boot check turns off.
        if switches.hooks || input_rules.is_some() {
            let warmer = class_name_of(file, &names.runtime("HookCheckWarmer")?);
            let checks = file.name(&names.runtime("WarmerChecks")?);
            let case = if switches.hooks {
                "HooksAndInputRules"
            } else {
                "InputRulesOnly"
            };

            body.push(Statement::Expression(chained(
                service_set(service_constant("HOOK_CHECK_WARMER_SERVICE"), warmer),
                vec![
                    (
                        "args",
                        vec![inline(vec![
                            ArrayEntry::listed(service_of("HOOKS_SERVICE")),
                            ArrayEntry::listed(contract.clone()),
                            ArrayEntry::listed(static_member(&checks, case)),
                        ])],
                    ),
                    ("tag", vec![dumped("kernel.cache_warmer")]),
                ],
            )));
        }

        let mut route_check_arguments = vec![
            ArrayEntry::listed(service(dumped(".inner"))),
            ArrayEntry::listed(contract),
            ArrayEntry::listed(static_member(&route_loader_name, "RESOURCE")),
            ArrayEntry::listed(Expression::Boolean(switches.framework_routes)),
        ];

        if !input.framework_route_controllers.is_empty() {
            route_check_arguments.push(ArrayEntry::listed(framework_controllers(
                input.framework_route_controllers,
            )));
        }

        body.push(Statement::Expression(chained(
            service_set(service_constant("ROUTE_CHECK_SERVICE"), route_check),
            vec![
                ("decorate", vec![dumped("routing.loader")]),
                ("args", vec![inline(route_check_arguments)]),
            ],
        )));
    }

    body.extend(flavour_statements(file)?);

    let mut config_parameter = parameter("config", Some(TypeUse::named("array")));

    config_parameter.default = None;

    Ok(method(
        "loadExtension",
        Visibility::Public,
        doc_lines("@param array<mixed> $config"),
        vec![
            config_parameter,
            parameter("container", Some(TypeUse::named(&container_type))),
            parameter("builder", Some(TypeUse::named(&builder_type))),
        ],
        Some(TypeUse::named("void")),
        Some(body),
    ))
}

fn build_method(input: &BundleInput<'_>, file: &mut PhpClassFile) -> Result<Method, TargetFailure> {
    let names = input.names;
    let container_type = file.type_name(CONTAINER_BUILDER);
    let pass_config = file.name(PASS_CONFIG);
    let pass_name = file.name(names.class_of(ClassRole::ControllerPass)?);
    let mut body = vec![
        Statement::Expression(static_call("parent", "build", vec![variable("container")])),
        Statement::Expression(call_on(
            variable("container"),
            "addCompilerPass",
            vec![
                instance(&pass_name, Vec::new()),
                static_member(&pass_config, "TYPE_BEFORE_OPTIMIZATION"),
                static_member(&pass_name, "PRIORITY"),
            ],
        )),
    ];

    if let Some(switches) = input.boot_check {
        let boot_check_pass = file.name(&names.runtime("BootCheckPass")?);
        let contract = class_name_of(file, names.class_of(ClassRole::Contract)?);
        let attribute = class_name_of(file, names.class_of(ClassRole::OperationAttribute)?);
        let settings = class_name_of(file, names.class_of(ClassRole::Settings)?);
        let pass = instance(
            &boot_check_pass,
            vec![
                Argument::positional(contract),
                Argument::positional(attribute),
                Argument::positional(self_constant("BOUNDARY_SERVICE")),
                Argument::positional(self_constant("INPUT_RESOLVER_SERVICE")),
                Argument::positional(self_constant("SETTINGS_SERVICE")),
                Argument::positional(settings),
                Argument::positional(Expression::Boolean(switches.handlers)),
            ],
        );

        body.push(Statement::Expression(call_on(
            variable("container"),
            "addCompilerPass",
            vec![
                pass,
                static_member(&pass_config, "TYPE_BEFORE_REMOVING"),
                static_member(&boot_check_pass, "PRIORITY"),
            ],
        )));
    }

    Ok(method(
        "build",
        Visibility::Public,
        Vec::new(),
        vec![parameter(
            "container",
            Some(TypeUse::named(&container_type)),
        )],
        Some(TypeUse::named("void")),
        Some(body),
    ))
}

fn boot_method(input: &BundleInput<'_>, file: &mut PhpClassFile) -> Result<Method, TargetFailure> {
    let names = input.names;
    let redaction = file.name(&names.runtime("DumpRedaction")?);
    let regeneration = file.name(&names.runtime("Regeneration")?);
    let subscriber = file.name(&names.runtime("BoundarySubscriber")?);
    let contract = class_name_of(file, names.class_of(ClassRole::Contract)?);

    Ok(method(
        "boot",
        Visibility::Public,
        doc_lines(
            "Checks the runtime version first (except while the generate command runs), then redacts credentials in\nVarDumper and refuses a worker runtime, which serves many requests from one container.",
        ),
        Vec::new(),
        Some(TypeUse::named("void")),
        Some(vec![
            Statement::Expression(static_call("parent", "boot", Vec::new())),
            Statement::Expression(static_call(
                &redaction,
                "register",
                vec![static_call(&regeneration, "contract", vec![contract])],
            )),
            Statement::Expression(static_call(
                &subscriber,
                "refuseWorker",
                vec![Expression::Member {
                    target: Box::new(Expression::This),
                    name: "container".to_owned(),
                }],
            )),
        ]),
    ))
}
