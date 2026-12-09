//! The `seampact_<api>` bundle configuration as the boundary reads it (`BundleFiles.php`,
//! `settings`): a literal value checked at the container build and an `%env()%` one when the
//! boundary reads it, so a value the configuration cannot hold is refused naming its key and the
//! accepted values, never the value.

use seampact_code_model::{
    ArrayEntry, ArrayLayout, Declaration, Expression, InterpolatedPart, LogicalOperator, Method,
    Modifier, PHP, PhpClassFile, Statement, TypeUse, Visibility, class_declaration, class_members,
    doc_lines, dumped, function_call, index_of, instance, method, parameter, public_constant,
    self_constant, static_call, this_member, variable,
};
use seampact_ir::{ContractIr, UrlForm};
use seampact_target::TargetFailure;

use crate::convention::ClassRole;
use crate::php::names::SymfonyNames;
use crate::php::syntax::{exclude_attribute, made_static, private_constant, string_type};

const CONTAINER_BUILDER: &str = "Symfony\\Component\\DependencyInjection\\ContainerBuilder";
const UNEXPECTED_VALUE: &str = "\\UnexpectedValueException";
const SETTINGS_DOC: &str = "The '{alias}' bundle configuration, a literal value checked at the container build\nand an `%env()%` one when the boundary reads it, so a value the configuration cannot hold is refused\nnaming its key and the accepted values, never the value.";

/// The settings class and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
pub(crate) fn settings_declaration(
    ir: &ContractIr,
    names: &SymfonyNames,
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let mut file = PhpClassFile::new(&PHP, names.class_of(ClassRole::Settings)?);
    let alias = names.configuration_alias();
    let writes_absolute_urls = ir.api.wire.urls == UrlForm::Absolute;
    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines(&SETTINGS_DOC.replace("{alias}", &alias)),
        vec![Modifier::Final, Modifier::Readonly],
    );
    let contract_settings = file.type_name(&names.runtime("ContractSettings")?);
    let env_value = file.name(&names.runtime("EnvValue")?);
    let public_origin = if writes_absolute_urls {
        Some(file.name(&names.runtime("PublicOrigin")?))
    } else {
        None
    };
    let container_type = file.type_name(CONTAINER_BUILDER);

    declaration.attributes = vec![exclude_attribute(&mut file)];
    declaration.implements = vec![TypeUse::named(&contract_settings)];

    let constants = vec![
        public_constant("ALIAS", Vec::new(), dumped(&alias)),
        private_constant("RESPONSES_VALUES", "", texts(&["strict", "warn"])),
        private_constant("TRUE_TEXTS", "", texts(&["true", "1"])),
        private_constant("FALSE_TEXTS", "", texts(&["false", "0", ""])),
        private_constant(
            "BODY_VALIDATION_REFUSAL",
            "",
            dumped(&format!(
                "The bundle configuration key {alias}.body_validation takes true or false."
            )),
        ),
    ];
    let methods = vec![
        constructor(writes_absolute_urls),
        literal_refusals(&alias, &env_value, &container_type),
        responses_of(&alias),
        body_validation(),
        responses_value(),
        responses_refusal(),
        body_validation_of(),
        public_origin_method(&alias, public_origin.as_deref()),
    ];

    declaration.members = class_members(constants, methods);

    Ok((file, declaration))
}

fn texts(values: &[&str]) -> Expression {
    Expression::Array {
        layout: ArrayLayout::Wrapped,
        entries: values
            .iter()
            .map(|value| ArrayEntry::listed(dumped(value)))
            .collect(),
    }
}

fn constructor(writes_absolute_urls: bool) -> Method {
    let promoted = |name: &str, type_name: &str| {
        let mut promoted = parameter(name, Some(TypeUse::named(type_name)));

        promoted.visibility = Some(Visibility::Private);

        promoted
    };
    let mut origin = promoted("publicOrigin", "mixed");

    if !writes_absolute_urls {
        origin.default = Some(Expression::Null);
    }

    let mut constructor = method(
        "__construct",
        Visibility::Public,
        doc_lines("@param array<mixed> $operations"),
        vec![
            promoted("responses", "mixed"),
            promoted("bodyValidation", "mixed"),
            promoted("operations", "array"),
            origin,
        ],
        None,
        Some(Vec::new()),
    );

    constructor.visibility = Some(Visibility::Public);

    constructor
}

fn config_entry(key: &str) -> Expression {
    Expression::Coalesce {
        value: Box::new(index_of(variable("config"), key)),
        fallback: Box::new(Expression::Null),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one straight-line tree of a single PHP method, no branch to split"
)]
fn literal_refusals(alias: &str, env_value: &str, container_type: &str) -> Method {
    let operation_responses = Expression::Interpolated(vec![
        InterpolatedPart::Text(format!("{alias}.operations.")),
        InterpolatedPart::Embedded(variable("operationId")),
        InterpolatedPart::Text(".responses".to_owned()),
    ]);
    let not_a_placeholder = |value: Expression| {
        Expression::Not(Box::new(static_call(
            env_value,
            "isPlaceholder",
            vec![variable("container"), value],
        )))
    };
    let refused = |check: Expression, value: Expression, refusal: Expression| Statement::If {
        condition: Expression::Logical {
            operator: LogicalOperator::And,
            operands: vec![
                Expression::IsNull(Box::new(check)),
                not_a_placeholder(value),
            ],
        },
        then: vec![Statement::Assign {
            target: Expression::Append(Box::new(variable("refusals"))),
            value: refusal,
        }],
        otherwise: Vec::new(),
    };

    let mut literal_refusals = method(
        "literalRefusals",
        Visibility::Public,
        doc_lines(
            "The refusal of each literal value outside its values, for the container build; an `%env()%` value is\nleft to the run-time check.\n\n@param array<mixed> $config\n@return list<string>",
        ),
        vec![
            parameter("config", Some(TypeUse::named("array"))),
            parameter("container", Some(TypeUse::named(container_type))),
        ],
        Some(TypeUse::named("array")),
        Some(vec![
            Statement::Assign {
                target: variable("literals"),
                value: Expression::Array {
                    layout: ArrayLayout::Inline,
                    entries: vec![ArrayEntry::keyed(
                        dumped(&format!("{alias}.responses")),
                        config_entry("responses"),
                    )],
                },
            },
            Statement::Assign {
                target: variable("operations"),
                value: Expression::Coalesce {
                    value: Box::new(index_of(variable("config"), "operations")),
                    fallback: Box::new(Expression::List(Vec::new())),
                },
            },
            Statement::ForEachEntry {
                collection: Expression::Conditional {
                    condition: Box::new(function_call("is_array", vec![variable("operations")])),
                    then: Box::new(variable("operations")),
                    otherwise: Box::new(Expression::List(Vec::new())),
                },
                key: "operationId".to_owned(),
                value: "operation".to_owned(),
                body: vec![Statement::If {
                    condition: Expression::Logical {
                        operator: LogicalOperator::And,
                        operands: vec![
                            function_call("is_array", vec![variable("operation")]),
                            Expression::IsNotNull(Box::new(Expression::Parenthesized(Box::new(
                                Expression::Coalesce {
                                    value: Box::new(index_of(variable("operation"), "responses")),
                                    fallback: Box::new(Expression::Null),
                                },
                            )))),
                        ],
                    },
                    then: vec![Statement::Assign {
                        target: Expression::Index {
                            target: Box::new(variable("literals")),
                            index: Box::new(operation_responses),
                        },
                        value: index_of(variable("operation"), "responses"),
                    }],
                    otherwise: Vec::new(),
                }],
            },
            Statement::BlankLine,
            Statement::Assign {
                target: variable("refusals"),
                value: Expression::List(Vec::new()),
            },
            Statement::ForEachEntry {
                collection: variable("literals"),
                key: "key".to_owned(),
                value: "value".to_owned(),
                body: vec![refused(
                    static_call("self", "responsesValue", vec![variable("value")]),
                    variable("value"),
                    static_call("self", "responsesRefusal", vec![variable("key")]),
                )],
            },
            Statement::BlankLine,
            Statement::Assign {
                target: variable("bodyValidation"),
                value: config_entry("body_validation"),
            },
            refused(
                static_call("self", "bodyValidationOf", vec![variable("bodyValidation")]),
                variable("bodyValidation"),
                self_constant("BODY_VALIDATION_REFUSAL"),
            ),
            Statement::BlankLine,
            Statement::Return(Some(variable("refusals"))),
        ]),
    );

    literal_refusals = made_static(literal_refusals);

    literal_refusals
}

fn responses_of(alias: &str) -> Method {
    let own = variable("own");

    method(
        "responsesOf",
        Visibility::Public,
        doc_lines("The outgoing check's mode of an operation: its own value, else the api's."),
        vec![parameter("operationId", Some(string_type()))],
        Some(string_type()),
        Some(vec![
            Statement::Assign {
                target: variable("operation"),
                value: Expression::Coalesce {
                    value: Box::new(Expression::Index {
                        target: Box::new(this_member("operations")),
                        index: Box::new(variable("operationId")),
                    }),
                    fallback: Box::new(Expression::Null),
                },
            },
            Statement::Assign {
                target: own.clone(),
                value: Expression::Conditional {
                    condition: Box::new(function_call("is_array", vec![variable("operation")])),
                    then: Box::new(Expression::Parenthesized(Box::new(Expression::Coalesce {
                        value: Box::new(index_of(variable("operation"), "responses")),
                        fallback: Box::new(Expression::Null),
                    }))),
                    otherwise: Box::new(Expression::Null),
                },
            },
            Statement::Assign {
                target: variable("value"),
                value: Expression::Coalesce {
                    value: Box::new(own.clone()),
                    fallback: Box::new(this_member("responses")),
                },
            },
            Statement::Assign {
                target: variable("key"),
                value: Expression::Conditional {
                    condition: Box::new(Expression::IsNull(Box::new(own))),
                    then: Box::new(dumped(&format!("{alias}.responses"))),
                    otherwise: Box::new(Expression::Interpolated(vec![
                        InterpolatedPart::Text(format!("{alias}.operations.")),
                        InterpolatedPart::Embedded(variable("operationId")),
                        InterpolatedPart::Text(".responses".to_owned()),
                    ])),
                },
            },
            Statement::BlankLine,
            Statement::Return(Some(throw_unless(
                static_call("self", "responsesValue", vec![variable("value")]),
                static_call("self", "responsesRefusal", vec![variable("key")]),
            ))),
        ]),
    )
}

fn throw_unless(value: Expression, refusal: Expression) -> Expression {
    Expression::Coalesce {
        value: Box::new(value),
        fallback: Box::new(Expression::Throw(Box::new(instance(
            UNEXPECTED_VALUE,
            vec![seampact_code_model::Argument::positional(refusal)],
        )))),
    }
}

fn body_validation() -> Method {
    method(
        "bodyValidation",
        Visibility::Public,
        doc_lines(
            "Whether the outgoing check validates success bodies; an environment value is text.",
        ),
        Vec::new(),
        Some(TypeUse::named("bool")),
        Some(vec![Statement::Return(Some(throw_unless(
            static_call(
                "self",
                "bodyValidationOf",
                vec![this_member("bodyValidation")],
            ),
            self_constant("BODY_VALIDATION_REFUSAL"),
        )))]),
    )
}

fn responses_value() -> Method {
    let value = variable("value");

    made_static(method(
        "responsesValue",
        Visibility::Private,
        doc_lines("The mode, or null for a value outside the modes."),
        vec![parameter("value", Some(TypeUse::named("mixed")))],
        Some(string_type().nullable()),
        Some(vec![Statement::Return(Some(Expression::Conditional {
            condition: Box::new(Expression::Logical {
                operator: LogicalOperator::And,
                operands: vec![
                    function_call("is_string", vec![value.clone()]),
                    function_call(
                        "in_array",
                        vec![
                            value.clone(),
                            self_constant("RESPONSES_VALUES"),
                            Expression::Boolean(true),
                        ],
                    ),
                ],
            }),
            then: Box::new(value),
            otherwise: Box::new(Expression::Null),
        }))]),
    ))
}

fn responses_refusal() -> Method {
    made_static(method(
        "responsesRefusal",
        Visibility::Private,
        Vec::new(),
        vec![parameter("key", Some(string_type()))],
        Some(string_type()),
        Some(vec![Statement::Return(Some(Expression::Interpolated(
            vec![
                InterpolatedPart::Text("The bundle configuration key ".to_owned()),
                InterpolatedPart::Embedded(variable("key")),
                InterpolatedPart::Text(" takes 'strict' or 'warn'.".to_owned()),
            ],
        )))]),
    ))
}

fn body_validation_of() -> Method {
    let value = variable("value");
    let lowered = function_call("strtolower", vec![value.clone()]);
    let text_in = |texts: &str| Statement::If {
        condition: Expression::Logical {
            operator: LogicalOperator::And,
            operands: vec![
                function_call("is_string", vec![value.clone()]),
                function_call(
                    "in_array",
                    vec![
                        lowered.clone(),
                        self_constant(texts),
                        Expression::Boolean(true),
                    ],
                ),
            ],
        },
        then: vec![Statement::Return(Some(Expression::Boolean(
            texts == "TRUE_TEXTS",
        )))],
        otherwise: Vec::new(),
    };

    made_static(method(
        "bodyValidationOf",
        Visibility::Private,
        doc_lines(
            "A boolean, or its text as an environment value gives it; null for any other value.",
        ),
        vec![parameter("value", Some(TypeUse::named("mixed")))],
        Some(TypeUse::named("bool").nullable()),
        Some(vec![
            Statement::If {
                condition: function_call("is_bool", vec![value.clone()]),
                then: vec![Statement::Return(Some(value.clone()))],
                otherwise: Vec::new(),
            },
            Statement::BlankLine,
            text_in("TRUE_TEXTS"),
            Statement::BlankLine,
            text_in("FALSE_TEXTS"),
            Statement::BlankLine,
            Statement::Return(Some(Expression::Null)),
        ]),
    ))
}

fn public_origin_method(alias: &str, public_origin: Option<&str>) -> Method {
    let origin = variable("origin");

    let Some(public_origin) = public_origin else {
        let set = this_member("publicOrigin");

        return method(
            "publicOrigin",
            Visibility::Public,
            doc_lines(
                "The api writes relative URLs, so no origin is set, as the boot check requires.",
            ),
            Vec::new(),
            Some(string_type().nullable()),
            Some(vec![
                Statement::If {
                    condition: Expression::Logical {
                        operator: LogicalOperator::And,
                        operands: vec![
                            Expression::IsNotNull(Box::new(set.clone())),
                            Expression::Binary {
                                left: Box::new(set),
                                operator: seampact_code_model::BinaryOperator::NotEqual,
                                right: Box::new(dumped("")),
                            },
                        ],
                    },
                    then: vec![Statement::Throw(instance(
                        UNEXPECTED_VALUE,
                        vec![seampact_code_model::Argument::positional(dumped(&format!(
                            "The bundle configuration key {alias}.public_origin is set, but the api writes relative URLs: remove it, or set api.wire.urls: absolute in the contract."
                        )))],
                    ))],
                    otherwise: Vec::new(),
                },
                Statement::BlankLine,
                Statement::Return(Some(Expression::Null)),
            ]),
        );
    };

    method(
        "publicOrigin",
        Visibility::Public,
        doc_lines("The origin absolute URLs start with, never read from the request."),
        Vec::new(),
        Some(string_type()),
        Some(vec![
            Statement::Assign {
                target: origin.clone(),
                value: this_member("publicOrigin"),
            },
            Statement::If {
                condition: Expression::Logical {
                    operator: LogicalOperator::Or,
                    operands: vec![
                        Expression::Not(Box::new(function_call("is_string", vec![origin.clone()]))),
                        Expression::Not(Box::new(static_call(
                            public_origin,
                            "isOrigin",
                            vec![origin.clone()],
                        ))),
                    ],
                },
                then: vec![Statement::Throw(instance(
                    UNEXPECTED_VALUE,
                    vec![seampact_code_model::Argument::positional(dumped(&format!(
                        "The bundle configuration key {alias}.public_origin takes the origin clients call: a scheme (http or https), a host and an optional port, such as https://api.example.com."
                    )))],
                ))],
                otherwise: Vec::new(),
            },
            Statement::BlankLine,
            Statement::Return(Some(origin)),
        ]),
    )
}
