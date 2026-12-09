//! The PHP array writer against Nette's dumper: each expected text is what `PsrPrinter` writes
//! for a class constant of that value, and the one-per-line layout and the PHP-only forms the
//! routes and config scripts use.

use seampact_code_model::{
    Argument, ArrayEntry, ArrayLayout, Attribute, Constant, Declaration, DeclarationKind,
    Expression, Item, PHP, SourceFile, Statement, Visibility, print_expression, print_source_file,
};

fn text(value: &str) -> Expression {
    Expression::StringLiteral(value.to_owned())
}

fn list(values: Vec<Expression>) -> Expression {
    Expression::Array {
        layout: ArrayLayout::Wrapped,
        entries: values.into_iter().map(ArrayEntry::listed).collect(),
    }
}

fn map(entries: Vec<(Expression, Expression)>) -> Expression {
    Expression::Array {
        layout: ArrayLayout::Wrapped,
        entries: entries
            .into_iter()
            .map(|(key, value)| ArrayEntry::keyed(key, value))
            .collect(),
    }
}

// The line a class holding one constant `VALUE` of `value` prints, constant included.
fn constant_text(value: Expression) -> String {
    let declaration = Declaration {
        permits: Vec::new(),
        kind: DeclarationKind::Class,
        name: "C".to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        extends: Vec::new(),
        implements: Vec::new(),
        members: vec![seampact_code_model::Member::Constant(Constant {
            name: "VALUE".to_owned(),
            doc: Vec::new(),
            visibility: Some(Visibility::Public),
            type_use: None,
            value,
        })],
    };
    let file = SourceFile {
        namespace: None,
        doc: Vec::new(),
        import_groups: Vec::new(),
        items: vec![Item::Declaration(declaration)],
    };
    let printed = print_source_file(&file, &PHP);
    let body = printed.split_once("class C\n{\n").map(|(_, body)| body);

    body.and_then(|body| body.strip_suffix("}\n"))
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn an_array_that_fits_stays_on_one_line() {
    assert_eq!(
        constant_text(list(vec![
            text("a"),
            text("b"),
            Expression::Integer(1),
            Expression::Boolean(true),
            Expression::Null,
            Expression::Number("1.5".to_owned()),
        ])),
        "    public const VALUE = ['a', 'b', 1, true, null, 1.5];\n"
    );
    assert_eq!(
        constant_text(list(Vec::new())),
        "    public const VALUE = [];\n"
    );
}

#[test]
fn the_keys_of_a_list_are_left_out_and_a_gap_shows_them() {
    let offset = Expression::Array {
        layout: ArrayLayout::Wrapped,
        entries: vec![
            ArrayEntry::keyed(Expression::Integer(5), text("a")),
            ArrayEntry::listed(text("b")),
            ArrayEntry::listed(text("c")),
        ],
    };
    let gap = map(vec![
        (Expression::Integer(200), text("a")),
        (Expression::Integer(404), text("b")),
    ]);
    let zero_based = map(vec![
        (Expression::Integer(0), text("a")),
        (Expression::Integer(1), text("b")),
    ]);

    assert_eq!(
        constant_text(offset),
        "    public const VALUE = [5 => 'a', 'b', 'c'];\n"
    );
    assert_eq!(
        constant_text(gap),
        "    public const VALUE = [200 => 'a', 404 => 'b'];\n"
    );
    assert_eq!(
        constant_text(zero_based),
        "    public const VALUE = ['a', 'b'];\n"
    );
}

#[test]
fn a_nested_array_fits_on_the_line_of_its_parent() {
    let nested = map(vec![
        (text("x"), Expression::Integer(1)),
        (
            text("y"),
            map(vec![
                (text("z"), Expression::Integer(2)),
                (
                    text("w"),
                    list(vec![
                        Expression::Integer(1),
                        Expression::Integer(2),
                        Expression::Integer(3),
                    ]),
                ),
            ]),
        ),
    ]);

    assert_eq!(
        constant_text(nested),
        "    public const VALUE = ['x' => 1, 'y' => ['z' => 2, 'w' => [1, 2, 3]]];\n"
    );
}

#[test]
fn an_array_past_the_line_width_wraps_one_entry_per_line_and_keeps_a_short_child_inline() {
    let long = map(vec![
        (
            text("first_long_key_name"),
            text("a long string value number one"),
        ),
        (
            text("second_long_key_name"),
            text("a long string value number two"),
        ),
        (text("third"), map(vec![(text("nested"), text("value"))])),
    ]);

    assert_eq!(
        constant_text(long),
        "    public const VALUE = [\n        'first_long_key_name' => 'a long string value number one',\n        'second_long_key_name' => 'a long string value number two',\n        'third' => ['nested' => 'value'],\n    ];\n"
    );
}

#[test]
fn the_definition_counts_toward_the_width_but_the_member_indentation_does_not() {
    // `public const VALUE = ` is 21 characters: a line of 99 more fits the 120, 100 do not.
    let fits = list(vec![text(&"a".repeat(95))]);
    let overflows = list(vec![text(&"a".repeat(96))]);

    assert_eq!(
        constant_text(fits),
        format!("    public const VALUE = ['{}'];\n", "a".repeat(95))
    );
    assert_eq!(
        constant_text(overflows),
        format!(
            "    public const VALUE = [\n        '{}',\n    ];\n",
            "a".repeat(96)
        )
    );
}

#[test]
fn strings_are_escaped_as_the_dumper_does() {
    assert_eq!(
        constant_text(list(vec![
            text("it's"),
            text("back\\slash"),
            text("new\nline"),
            text("dollar$"),
        ])),
        "    public const VALUE = ['it\\'s', 'back\\slash', \"new\\nline\", 'dollar$'];\n"
    );
}

#[test]
fn one_per_line_writes_every_level_on_its_own_lines() {
    let rules = Expression::Array {
        layout: ArrayLayout::OnePerLine,
        entries: vec![
            ArrayEntry::keyed(
                Expression::ExportedString("path.id".to_owned()),
                Expression::Array {
                    layout: ArrayLayout::OnePerLine,
                    entries: vec![
                        ArrayEntry::listed(Expression::ExportedString("bail".to_owned())),
                        ArrayEntry::listed(Expression::New {
                            class: "TypeRule".to_owned(),
                            arguments: vec![Argument::positional(Expression::Variable(
                                "input".to_owned(),
                            ))],
                        }),
                    ],
                },
            ),
            ArrayEntry::keyed(
                Expression::ExportedString("placeholders".to_owned()),
                list(vec![text("a"), text("b")]),
            ),
            ArrayEntry::keyed(
                Expression::ExportedString("none".to_owned()),
                Expression::Array {
                    layout: ArrayLayout::OnePerLine,
                    entries: Vec::new(),
                },
            ),
        ],
    };

    assert_eq!(
        print_expression(&rules, &PHP),
        "[\n    'path.id' => [\n        'bail',\n        new TypeRule($input),\n    ],\n    'placeholders' => ['a', 'b'],\n    'none' => [],\n]"
    );
}

#[test]
fn an_exported_string_escapes_only_the_quote_and_the_backslash() {
    let pattern = Expression::ExportedString("regex:/^\\d+'$/u".to_owned());
    let with_nul = Expression::ExportedString("a\0b".to_owned());

    assert_eq!(print_expression(&pattern, &PHP), "'regex:/^\\\\d+\\'$/u'");
    assert_eq!(print_expression(&with_nul, &PHP), "'a' . \"\\0\" . 'b'");
}

#[test]
fn the_php_forms_print_as_a_routes_script_writes_them() {
    let route = Expression::Variable("route".to_owned());
    let index = |key: &str| Expression::Index {
        target: Box::new(route.clone()),
        index: Box::new(Expression::ExportedString(key.to_owned())),
    };
    let kind = Expression::Conditional {
        condition: Box::new(Expression::Parenthesized(Box::new(Expression::Coalesce {
            value: Box::new(index("signed")),
            fallback: Box::new(Expression::Boolean(false)),
        }))),
        then: Box::new(Expression::ExportedString("signed".to_owned())),
        otherwise: Box::new(index("access")),
    };
    let tag = Expression::Concat(vec![
        Expression::StaticMember {
            class: "Hooks".to_owned(),
            name: "TAG_PREFIX".to_owned(),
        },
        Expression::ExportedString("tasks".to_owned()),
    ]);
    let guard = Expression::Conditional {
        condition: Box::new(Expression::InstanceOf {
            value: Box::new(Expression::Variable("input".to_owned())),
            class: "Input".to_owned(),
        }),
        then: Box::new(Expression::Variable("input".to_owned())),
        otherwise: Box::new(Expression::Throw(Box::new(Expression::New {
            class: "\\LogicException".to_owned(),
            arguments: vec![Argument::positional(text("no"))],
        }))),
    };

    assert_eq!(
        print_expression(&kind, &PHP),
        "($route['signed'] ?? false) ? 'signed' : $route['access']"
    );
    assert_eq!(print_expression(&tag, &PHP), "Hooks::TAG_PREFIX . 'tasks'");
    assert_eq!(
        print_expression(&guard, &PHP),
        "$input instanceof Input ? $input : throw new \\LogicException('no')"
    );
    assert_eq!(
        print_expression(&Expression::Spread(Box::new(route)), &PHP),
        "...$route"
    );
}

#[test]
fn a_script_prints_its_statements_at_the_top_level_with_a_loop() {
    let statements = vec![
        Statement::Comment("The routes.".to_owned()),
        Statement::ForEach {
            collection: Expression::StaticMember {
                class: "self".to_owned(),
                name: "ROUTES".to_owned(),
            },
            value: "route".to_owned(),
            body: vec![Statement::Expression(Expression::Call {
                callee: Box::new(Expression::Name("register".to_owned())),
                arguments: vec![Argument::positional(Expression::Variable(
                    "route".to_owned(),
                ))],
            })],
        },
    ];
    let file = SourceFile {
        namespace: None,
        doc: Vec::new(),
        import_groups: Vec::new(),
        items: vec![Item::Script(statements)],
    };

    assert_eq!(
        print_source_file(&file, &PHP),
        "<?php\n\ndeclare(strict_types=1);\n\n// The routes.\nforeach (self::ROUTES as $route) {\n    register($route);\n}\n"
    );
}

#[test]
fn an_exported_array_is_var_export_with_its_keys_written() {
    let controllers = Expression::Array {
        layout: ArrayLayout::Exported,
        entries: vec![
            ArrayEntry::listed(Expression::ExportedString("a.b".to_owned())),
            ArrayEntry::listed(Expression::ExportedString("it's".to_owned())),
        ],
    };

    assert_eq!(
        print_expression(&controllers, &PHP),
        "array (\n  0 => 'a.b',\n  1 => 'it\\'s',\n)"
    );
}

#[test]
fn a_value_over_several_lines_stays_inside_its_one_per_line_entry() {
    let operations = Expression::Array {
        layout: ArrayLayout::OnePerLine,
        entries: vec![ArrayEntry::listed(Expression::NewOnePerLine {
            class: "Get".to_owned(),
            arguments: vec![Argument {
                name: Some("name".to_owned()),
                value: text("a"),
            }],
        })],
    };

    assert_eq!(
        print_expression(&operations, &PHP),
        "[\n    new Get(\n        name: 'a',\n    ),\n]"
    );
}

// The class line a declaration holding `attribute` prints.
fn attribute_lines(attribute: Attribute) -> String {
    let declaration = Declaration {
        permits: Vec::new(),
        kind: DeclarationKind::Class,
        name: "C".to_owned(),
        doc: Vec::new(),
        attributes: vec![attribute],
        visibility: None,
        modifiers: Vec::new(),
        extends: Vec::new(),
        implements: Vec::new(),
        members: Vec::new(),
    };
    let file = SourceFile {
        namespace: None,
        doc: Vec::new(),
        import_groups: Vec::new(),
        items: vec![Item::Declaration(declaration)],
    };
    let printed = print_source_file(&file, &PHP);

    printed
        .split_once("declare(strict_types=1);\n\n")
        .map(|(_, rest)| rest.to_owned())
        .unwrap_or_default()
}

fn named(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}

#[test]
fn an_attribute_of_several_arguments_wraps_when_one_holds_a_newline_or_the_line_is_long() {
    let short = Attribute {
        name: "Resource".to_owned(),
        arguments: vec![named("a", text("x")), named("b", text("y"))],
    };
    let with_newline = Attribute {
        name: "Resource".to_owned(),
        arguments: vec![
            named("a", text("x")),
            named(
                "b",
                Expression::Array {
                    layout: ArrayLayout::OnePerLine,
                    entries: vec![ArrayEntry::listed(text("y"))],
                },
            ),
        ],
    };
    let long = Attribute {
        name: "Resource".to_owned(),
        arguments: vec![
            named("a", text(&"x".repeat(80))),
            named("b", text(&"y".repeat(40))),
        ],
    };

    assert_eq!(
        attribute_lines(short),
        "#[Resource(a: 'x', b: 'y')]\nclass C\n{\n}\n"
    );
    assert_eq!(
        attribute_lines(with_newline),
        "#[Resource(\n    a: 'x',\n    b: [\n        'y',\n    ],\n)]\nclass C\n{\n}\n"
    );
    assert!(attribute_lines(long).starts_with("#[Resource(\n    a: 'xxx"));
}
