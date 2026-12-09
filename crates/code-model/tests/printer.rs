//! The printer under the three languages' rules, on small trees, in the 1.x layout.

use seampact_code_model::{
    Argument, Constant, Declaration, DeclarationKind, EnumCase, Expression, Field, Import,
    ImportKind, Item, JAVA, Member, Method, Modifier, PHP, PYTHON, Parameter, SourceFile,
    Statement, TypeUse, Visibility, print_source_file, print_statements,
};

/// `if (value is null) { return default; }`, then `return value;`.
fn null_guard() -> Vec<Statement> {
    vec![
        Statement::If {
            condition: Expression::IsNull(Box::new(Expression::Variable("value".to_owned()))),
            then: vec![Statement::Return(Some(Expression::StringLiteral(
                "none".to_owned(),
            )))],
            otherwise: Vec::new(),
        },
        Statement::BlankLine,
        Statement::Return(Some(Expression::Variable("value".to_owned()))),
    ]
}

#[test]
fn one_if_with_a_return_prints_under_each_language() {
    let statements = null_guard();

    assert_eq!(
        print_statements(&statements, 1, &PHP),
        "    if ($value === null) {\n        return 'none';\n    }\n\n    return $value;\n"
    );
    assert_eq!(
        print_statements(&statements, 1, &PYTHON),
        "    if value is None:\n        return \"none\"\n\n    return value\n"
    );
    assert_eq!(
        print_statements(&statements, 1, &JAVA.with_indent_width(2)),
        "  if (value == null) {\n    return \"none\";\n  }\n\n  return value;\n"
    );
}

#[test]
fn an_else_branch_and_an_empty_python_body() {
    let statements = vec![Statement::If {
        condition: Expression::Not(Box::new(Expression::Variable("ready".to_owned()))),
        then: Vec::new(),
        otherwise: vec![Statement::Throw(Expression::New {
            class: "Failure".to_owned(),
            arguments: Vec::new(),
        })],
    }];

    assert_eq!(
        print_statements(&statements, 0, &PYTHON),
        "if not ready:\n    pass\nelse:\n    raise Failure()\n"
    );
    assert_eq!(
        print_statements(&statements, 0, &PHP),
        "if (!$ready) {\n} else {\n    throw new Failure();\n}\n"
    );
}

fn error_class() -> Declaration {
    Declaration {
        permits: Vec::new(),
        kind: DeclarationKind::Class,
        name: "ApiNotFoundError".to_owned(),
        doc: vec!["The error 'api.not_found'.".to_owned()],
        attributes: Vec::new(),
        visibility: None,
        modifiers: vec![Modifier::Final],
        extends: vec![TypeUse::named("TasksContractException")],
        implements: Vec::new(),
        members: vec![
            Member::Constant(Constant {
                name: "CODE".to_owned(),
                doc: Vec::new(),
                visibility: Some(Visibility::Public),
                type_use: None,
                value: Expression::StringLiteral("api.not_found".to_owned()),
            }),
            Member::Constant(Constant {
                name: "STATUS".to_owned(),
                doc: Vec::new(),
                visibility: Some(Visibility::Public),
                type_use: None,
                value: Expression::Integer(404),
            }),
            Member::Method(Method {
                throws: Vec::new(),
                default_value: None,
                name: "contractCode".to_owned(),
                doc: Vec::new(),
                attributes: Vec::new(),
                visibility: Some(Visibility::Public),
                modifiers: Vec::new(),
                parameters: Vec::new(),
                returns: Some(TypeUse::named("string")),
                body: Some(vec![Statement::Return(Some(Expression::StaticMember {
                    class: "self".to_owned(),
                    name: "CODE".to_owned(),
                }))]),
            }),
        ],
    }
}

#[test]
fn a_php_class_keeps_the_nette_layout() {
    let file = SourceFile {
        namespace: Some("Seampact\\Golden\\Tasks".to_owned()),
        doc: Vec::new(),
        import_groups: vec![vec![Import {
            path: "Seampact\\Codegen\\Runtime\\ContractException".to_owned(),
            alias: None,
            kind: ImportKind::Class,
        }]],
        items: vec![Item::Declaration(error_class())],
    };

    assert_eq!(
        print_source_file(&file, &PHP),
        "<?php\n\ndeclare(strict_types=1);\n\nnamespace Seampact\\Golden\\Tasks;\n\n\
         use Seampact\\Codegen\\Runtime\\ContractException;\n\n\
         /**\n * The error 'api.not_found'.\n */\n\
         final class ApiNotFoundError extends TasksContractException\n{\n\
         \x20   public const CODE = 'api.not_found';\n\
         \x20   public const STATUS = 404;\n\n\
         \x20   public function contractCode(): string\n    {\n        return self::CODE;\n    }\n}\n"
    );
}

#[test]
fn a_java_record_and_enum_keep_the_javapoet_layout() {
    let record = Declaration {
        permits: Vec::new(),
        kind: DeclarationKind::Record,
        name: "Task".to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: Some(Visibility::Public),
        modifiers: Vec::new(),
        extends: Vec::new(),
        implements: Vec::new(),
        members: vec![Member::Field(Field {
            name: "title".to_owned(),
            doc: Vec::new(),
            attributes: Vec::new(),
            visibility: None,
            modifiers: Vec::new(),
            type_use: Some(TypeUse::Named {
                name: "List".to_owned(),
                arguments: vec![TypeUse::named("String")],
            }),
            default: None,
        })],
    };
    let enumeration = Declaration {
        permits: Vec::new(),
        kind: DeclarationKind::Enum { backing: None },
        name: "Status".to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: Some(Visibility::Public),
        modifiers: Vec::new(),
        extends: Vec::new(),
        implements: Vec::new(),
        members: vec![
            Member::EnumCase(EnumCase {
                name: "OPEN".to_owned(),
                doc: Vec::new(),
                attributes: Vec::new(),
                value: Some(Expression::StringLiteral("open".to_owned())),
            }),
            Member::EnumCase(EnumCase {
                name: "DONE".to_owned(),
                doc: Vec::new(),
                attributes: Vec::new(),
                value: Some(Expression::StringLiteral("done".to_owned())),
            }),
        ],
    };
    let file = SourceFile {
        namespace: Some("com.example.tasks".to_owned()),
        doc: Vec::new(),
        import_groups: vec![vec![Import {
            path: "java.util.List".to_owned(),
            alias: None,
            kind: ImportKind::Class,
        }]],
        items: vec![Item::Declaration(record), Item::Declaration(enumeration)],
    };

    assert_eq!(
        print_source_file(&file, &JAVA),
        "package com.example.tasks;\n\nimport java.util.List;\n\n\
         public record Task(List<String> title) {\n}\n\n\
         public enum Status {\n    OPEN(\"open\"),\n\n    DONE(\"done\")\n}\n"
    );
}

#[test]
fn a_python_module_keeps_the_ruff_layout() {
    let dataclass = Declaration {
        permits: Vec::new(),
        kind: DeclarationKind::Record,
        name: "Task".to_owned(),
        doc: vec!["One task.".to_owned()],
        attributes: vec![seampact_code_model::Attribute {
            name: "_dataclasses.dataclass".to_owned(),
            arguments: vec![Argument {
                name: Some("frozen".to_owned()),
                value: Expression::Boolean(true),
            }],
        }],
        visibility: None,
        modifiers: Vec::new(),
        extends: Vec::new(),
        implements: Vec::new(),
        members: vec![
            Member::Field(Field {
                name: "title".to_owned(),
                doc: Vec::new(),
                attributes: Vec::new(),
                visibility: None,
                modifiers: Vec::new(),
                type_use: Some(TypeUse::named("str").nullable()),
                default: Some(Expression::Null),
            }),
            Member::Method(Method {
                throws: Vec::new(),
                default_value: None,
                name: "label".to_owned(),
                doc: Vec::new(),
                attributes: Vec::new(),
                visibility: None,
                modifiers: Vec::new(),
                parameters: vec![Parameter {
                    name: "prefix".to_owned(),
                    attributes: Vec::new(),
                    visibility: None,
                    modifiers: Vec::new(),
                    type_use: Some(TypeUse::named("str")),
                    default: None,
                }],
                returns: Some(TypeUse::named("str")),
                body: Some(vec![Statement::Return(Some(Expression::Variable(
                    "prefix".to_owned(),
                )))]),
            }),
        ],
    };
    let file = SourceFile {
        namespace: None,
        doc: vec!["The api's schemas.".to_owned()],
        import_groups: vec![
            vec![Import {
                path: "dataclasses".to_owned(),
                alias: Some("_dataclasses".to_owned()),
                kind: ImportKind::Class,
            }],
            vec![Import {
                path: ".operations".to_owned(),
                alias: Some("_operations".to_owned()),
                kind: ImportKind::Class,
            }],
        ],
        items: vec![
            Item::Declaration(dataclass),
            Item::Function(free_function()),
        ],
    };

    assert_eq!(
        print_source_file(&file, &PYTHON),
        "\"\"\"The api's schemas.\"\"\"\n\nimport dataclasses as _dataclasses\n\n\
         from . import operations as _operations\n\n\n\
         @_dataclasses.dataclass(frozen=True)\nclass Task:\n    \"\"\"One task.\"\"\"\n\n\
         \x20   title: str | None = None\n\n\
         \x20   def label(self, prefix: str) -> str:\n        return prefix\n\n\n\
         def schemas() -> list[str]:\n    return []\n"
    );
}

/// A module-level Python function, outside any declaration.
fn free_function() -> Method {
    Method {
        throws: Vec::new(),
        default_value: None,
        name: "schemas".to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        parameters: Vec::new(),
        returns: Some(TypeUse::Named {
            name: "list".to_owned(),
            arguments: vec![TypeUse::named("str")],
        }),
        body: Some(vec![Statement::Return(Some(Expression::List(Vec::new())))]),
    }
}

#[test]
fn a_php_parameter_groups_its_attributes_in_one_bracket_pair() {
    let parameter = Parameter {
        name: "secret".to_owned(),
        attributes: ["Assert\\NotNull", "\\SensitiveParameter"]
            .map(|name| seampact_code_model::Attribute {
                name: name.to_owned(),
                arguments: Vec::new(),
            })
            .to_vec(),
        visibility: None,
        modifiers: Vec::new(),
        type_use: Some(TypeUse::named("string")),
        default: None,
    };
    let method = Method {
        throws: Vec::new(),
        default_value: None,
        name: "open".to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: Some(Visibility::Public),
        modifiers: Vec::new(),
        parameters: vec![parameter],
        returns: None,
        body: Some(Vec::new()),
    };
    let printed = print_source_file(
        &SourceFile {
            namespace: None,
            doc: Vec::new(),
            import_groups: Vec::new(),
            items: vec![Item::Function(method)],
        },
        &PHP,
    );

    assert!(
        printed.contains("    #[Assert\\NotNull, \\SensitiveParameter]\n"),
        "printed: {printed}"
    );
}
