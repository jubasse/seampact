//! Java declarations printed as the 1.x `JavaPoet` files of the Spring Boot oracle tree: member
//! order, wrapped signatures, annotation forms and the modifiers an interface implies.

use std::fs;

use seampact_code_model::{
    Argument, Attribute, Constant, Declaration, DeclarationKind, EnumCase, Expression, Field,
    Import, ImportKind, Item, JAVA, Member, Method, Modifier, Parameter, SourceFile, Statement,
    TypeUse, Visibility, named_argument, print_source_file,
};
use seampact_target_testing::TestResult;

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/spring-boot/tasks/src/main/java/api/com/example/api"
);
const GENERATED_HEADER_LINES: usize = 1;
const PACKAGE_PREFIX: &str = "package ";
const IMPORT_PREFIX: &str = "import ";

/// The oracle file `relative_path` without its generated header, with its package and imports.
fn oracle(relative_path: &str) -> TestResult<(String, Vec<String>, String)> {
    let text = fs::read_to_string(format!("{ORACLE}/{relative_path}"))?;
    let body: String = text
        .split_inclusive('\n')
        .skip(GENERATED_HEADER_LINES)
        .collect();
    let package = body
        .lines()
        .find_map(|line| line.strip_prefix(PACKAGE_PREFIX))
        .map(|line| line.trim_end_matches(';').to_owned())
        .unwrap_or_default();
    let imports = body
        .lines()
        .filter_map(|line| line.strip_prefix(IMPORT_PREFIX))
        .map(|line| line.trim_end_matches(';').to_owned())
        .collect();

    Ok((package, imports, body))
}

/// Prints `declaration` as `relative_path`'s file and compares it with the oracle file.
fn assert_prints_as_oracle(relative_path: &str, declaration: Declaration) -> TestResult {
    let (package, imports, expected) = oracle(relative_path)?;
    let file = SourceFile {
        namespace: Some(package),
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
        items: vec![Item::Declaration(declaration)],
    };

    assert_eq!(print_source_file(&file, &JAVA), expected, "{relative_path}");

    Ok(())
}

fn declaration(kind: DeclarationKind, name: &str) -> Declaration {
    Declaration {
        kind,
        name: name.to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: Some(Visibility::Public),
        modifiers: Vec::new(),
        extends: Vec::new(),
        implements: Vec::new(),
        permits: Vec::new(),
        members: Vec::new(),
    }
}

fn method(name: &str, returns: Option<TypeUse>, body: Option<Vec<Statement>>) -> Method {
    Method {
        name: name.to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: Some(Visibility::Public),
        modifiers: Vec::new(),
        parameters: Vec::new(),
        returns,
        throws: Vec::new(),
        default_value: None,
        body,
    }
}

fn parameter(name: &str, type_use: TypeUse) -> Parameter {
    Parameter {
        name: name.to_owned(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        type_use: Some(type_use),
        default: None,
    }
}

fn field(name: &str, type_use: TypeUse, attributes: Vec<Attribute>) -> Field {
    Field {
        name: name.to_owned(),
        doc: Vec::new(),
        attributes,
        visibility: None,
        modifiers: Vec::new(),
        type_use: Some(type_use),
        default: None,
    }
}

fn annotation(name: &str, arguments: Vec<Argument>) -> Attribute {
    Attribute {
        name: name.to_owned(),
        arguments,
    }
}

fn text(value: &str) -> Expression {
    Expression::StringLiteral(value.to_owned())
}

fn name(value: &str) -> Expression {
    Expression::Name(value.to_owned())
}

fn call(callee: Expression, arguments: Vec<Expression>) -> Expression {
    Expression::Call {
        callee: Box::new(callee),
        arguments: arguments.into_iter().map(Argument::positional).collect(),
    }
}

fn member(target: Expression, member_name: &str) -> Expression {
    Expression::Member {
        target: Box::new(target),
        name: member_name.to_owned(),
    }
}

fn returning(value: Expression) -> Vec<Statement> {
    vec![Statement::Return(Some(value))]
}

#[test]
fn an_enum_of_annotated_constants_keeps_a_blank_line_between_them() -> TestResult {
    let mut task_state = declaration(DeclarationKind::Enum { backing: None }, "TaskState");

    for (constant, wire) in [("OPEN", "open"), ("DONE", "done"), ("ARCHIVED", "archived")] {
        task_state.members.push(Member::EnumCase(EnumCase {
            name: constant.to_owned(),
            doc: Vec::new(),
            attributes: vec![annotation(
                "JsonProperty",
                vec![Argument::positional(text(wire))],
            )],
            value: None,
        }));
    }

    assert_prints_as_oracle("schemas/TaskState.java", task_state)
}

#[test]
fn a_sealed_interface_nests_its_record_without_the_implied_modifiers() -> TestResult {
    let result = TypeUse::named("GetTaskResult");
    let mut status_record = declaration(DeclarationKind::Record, "Status200");

    status_record.visibility = None;
    status_record.modifiers = vec![Modifier::Static];
    status_record.attributes = vec![annotation(
        "JsonInclude",
        vec![Argument::positional(Expression::StaticMember {
            class: "JsonInclude.Include".to_owned(),
            name: "NON_ABSENT".to_owned(),
        })],
    )];
    status_record.implements = vec![result];
    status_record.members = vec![
        Member::Field(field(
            "body",
            TypeUse::named("Task"),
            vec![
                annotation("Valid", Vec::new()),
                annotation("NotNull", Vec::new()),
            ],
        )),
        Member::Method(Method {
            attributes: vec![annotation("Override", Vec::new())],
            returns: Some(TypeUse::named("String")),
            ..method(
                "toString",
                None,
                Some(returning(Expression::Concat(vec![
                    text("Status200[body="),
                    call(member(Expression::This, "body"), Vec::new()),
                    text("]"),
                ]))),
            )
        }),
    ];

    let mut interface = declaration(DeclarationKind::Interface, "GetTaskResult");

    interface.modifiers = vec![Modifier::Sealed];
    interface.permits = vec![
        TypeUse::named("GetTaskResult.Status200"),
        TypeUse::named("GetTaskErrors"),
    ];
    interface.members = vec![Member::Declaration(status_record)];

    assert_prints_as_oracle("GetTaskResult.java", interface)
}

#[test]
fn a_record_wraps_its_components_after_a_comma_at_the_line_width() -> TestResult {
    let injected = |id: &str| {
        vec![
            annotation(
                "JacksonInject",
                vec![
                    named_argument("value", text(id)),
                    named_argument(
                        "useInput",
                        Expression::StaticMember {
                            class: "OptBoolean".to_owned(),
                            name: "FALSE".to_owned(),
                        },
                    ),
                ],
            ),
            annotation("JsonIgnore", Vec::new()),
        ]
    };
    let required = |class: &str| TypeUse::named(class);
    let validated = || {
        vec![
            annotation("Valid", Vec::new()),
            annotation("NotNull", Vec::new()),
        ]
    };
    let mut input = declaration(DeclarationKind::Record, "GetTaskInput");

    input.attributes = vec![annotation(
        "JsonInclude",
        vec![Argument::positional(Expression::StaticMember {
            class: "JsonInclude.Include".to_owned(),
            name: "NON_ABSENT".to_owned(),
        })],
    )];
    input.members = vec![
        Member::Field(field("path", required("GetTaskPath"), validated())),
        Member::Field(field("headers", required("GetTaskHeaders"), validated())),
        Member::Field(field(
            "principal",
            required("UserPrincipal"),
            injected("principal"),
        )),
        Member::Field(field(
            "scopes",
            required("GetTaskScopes"),
            injected("scopes"),
        )),
        Member::Method(Method {
            attributes: vec![annotation("Override", Vec::new())],
            returns: Some(TypeUse::named("String")),
            ..method(
                "toString",
                None,
                Some(returning(Expression::Concat(vec![
                    text("GetTaskInput[path="),
                    call(member(Expression::This, "path"), Vec::new()),
                    text(", headers="),
                    call(member(Expression::This, "headers"), Vec::new()),
                    text("]"),
                ]))),
            )
        }),
    ];

    assert_prints_as_oracle("GetTaskInput.java", input)
}

#[test]
fn a_class_prints_constants_fields_constructors_then_methods() -> TestResult {
    let params = TypeUse::named("ApiSchemaInvalidParams");
    let mut error = declaration(DeclarationKind::Class, "ApiSchemaInvalidError");

    error.modifiers = vec![Modifier::Final];
    error.extends = vec![TypeUse::named("TasksContractException")];
    error.members = vec![
        Member::Method(Method {
            attributes: vec![annotation("Override", Vec::new())],
            returns: Some(TypeUse::named("String")),
            ..method("code", None, Some(returning(text("api.schema_invalid"))))
        }),
        Member::Method(Method {
            attributes: vec![annotation("Override", Vec::new())],
            returns: Some(TypeUse::named("int")),
            ..method("status", None, Some(returning(Expression::Integer(400))))
        }),
        Member::Method(Method {
            attributes: vec![annotation("Override", Vec::new())],
            returns: Some(TypeUse::named("String")),
            ..method(
                "toString",
                None,
                Some(returning(Expression::Concat(vec![
                    text("ApiSchemaInvalidError[code="),
                    call(member(Expression::This, "code"), Vec::new()),
                    text(", params="),
                    call(member(Expression::This, "params"), Vec::new()),
                    text("]"),
                ]))),
            )
        }),
        Member::Method(Method {
            returns: Some(params.clone()),
            ..method("params", None, Some(returning(name("params"))))
        }),
        Member::Method(Method {
            parameters: vec![Parameter {
                attributes: vec![
                    annotation("Valid", Vec::new()),
                    annotation("NotNull", Vec::new()),
                ],
                ..parameter("params", params.clone())
            }],
            ..method(
                "ApiSchemaInvalidError",
                None,
                Some(vec![
                    Statement::Expression(call(name("super"), vec![text("api.schema_invalid")])),
                    Statement::Assign {
                        target: member(Expression::This, "params"),
                        value: call(
                            member(name("Objects"), "requireNonNull"),
                            vec![name("params"), text("params")],
                        ),
                    },
                ]),
            )
        }),
        Member::Field(Field {
            visibility: Some(Visibility::Private),
            modifiers: vec![Modifier::Final, Modifier::Transient],
            ..field("params", params, Vec::new())
        }),
        Member::Constant(Constant {
            name: "serialVersionUID".to_owned(),
            doc: Vec::new(),
            visibility: Some(Visibility::Private),
            type_use: Some(TypeUse::named("long")),
            value: Expression::Number("1L".to_owned()),
        }),
    ];

    assert_prints_as_oracle("ApiSchemaInvalidError.java", error)
}
