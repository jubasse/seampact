//! The PHP forms of closures, interpolated strings, logical chains, `match` and keyed loops, as
//! the Symfony target's bundle and validators write them.

use seampact_code_model::{
    Argument, Closure, ClosureBody, Expression, InterpolatedPart, LogicalOperator, MatchArm,
    Modifier, PHP, Parameter, Statement, TypeUse, call_on, dumped, function_call, instance,
    print_expression, print_statements, variable,
};

fn typed_parameter(name: &str, type_name: &str) -> Parameter {
    Parameter {
        name: name.to_owned(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        type_use: Some(TypeUse::named(type_name)),
        default: None,
    }
}

#[test]
fn an_arrow_function_is_one_expression_after_its_arrow() {
    let closure = Expression::Closure(Box::new(Closure {
        modifiers: vec![Modifier::Static],
        parameters: vec![typed_parameter("items", "array")],
        returns: Some(TypeUse::named("bool")),
        body: ClosureBody::Value(Expression::Boolean(true)),
    }));

    assert_eq!(
        print_expression(&closure, &PHP),
        "static fn (array $items): bool => true"
    );
}

#[test]
fn a_closure_block_indents_its_statements_under_its_signature() {
    let closure = Expression::Closure(Box::new(Closure {
        modifiers: Vec::new(),
        parameters: Vec::new(),
        returns: Some(TypeUse::named("never")),
        body: ClosureBody::Statements(vec![Statement::Throw(instance(
            "\\LogicException",
            vec![Argument::positional(dumped("no"))],
        ))]),
    }));

    assert_eq!(
        print_expression(&closure, &PHP),
        "function (): never {\n    throw new \\LogicException('no');\n}"
    );
}

#[test]
fn an_interpolated_string_escapes_its_text_and_braces_its_expressions() {
    let string = Expression::Interpolated(vec![
        InterpolatedPart::Text("key \"a\" costs $5 ".to_owned()),
        InterpolatedPart::Embedded(variable("name")),
        InterpolatedPart::Text(".".to_owned()),
    ]);

    assert_eq!(
        print_expression(&string, &PHP),
        r#""key \"a\" costs \$5 {$name}.""#
    );
}

#[test]
fn a_logical_chain_parenthesises_none_of_its_operands() {
    let chain = Expression::Logical {
        operator: LogicalOperator::Or,
        operands: vec![
            Expression::IsNull(Box::new(variable("type"))),
            Expression::Not(Box::new(function_call("is_string", vec![variable("type")]))),
        ],
    };

    assert_eq!(
        print_expression(&chain, &PHP),
        "$type === null || !is_string($type)"
    );
}

#[test]
fn a_match_writes_one_arm_per_line_and_default_for_the_arm_without_condition() {
    let matched = Expression::Match {
        subject: Box::new(variable("id")),
        arms: vec![
            MatchArm {
                condition: Some(dumped("a")),
                value: instance("A", Vec::new()),
            },
            MatchArm {
                condition: None,
                value: Expression::Null,
            },
        ],
    };

    assert_eq!(
        print_expression(&matched, &PHP),
        "match ($id) {\n    'a' => new A(),\n    default => null,\n}"
    );
}

#[test]
fn a_creation_one_per_line_ends_every_argument_with_a_comma() {
    let creation = Expression::NewOnePerLine {
        class: "Member".to_owned(),
        arguments: vec![
            Argument::positional(Expression::Integer(1)),
            Argument {
                name: Some("checks".to_owned()),
                value: call_on(variable("a"), "b", Vec::new()),
            },
        ],
    };

    assert_eq!(
        print_expression(&creation, &PHP),
        "new Member(\n    1,\n    checks: $a->b(),\n)"
    );
}

#[test]
fn a_keyed_loop_binds_the_key_and_the_value_and_continue_ends_a_round() {
    let statements = vec![Statement::ForEachEntry {
        collection: variable("definitions"),
        key: "id".to_owned(),
        value: "definition".to_owned(),
        body: vec![Statement::Continue],
    }];

    assert_eq!(
        print_statements(&statements, 0, &PHP),
        "foreach ($definitions as $id => $definition) {\n    continue;\n}\n"
    );
}

#[test]
fn an_inline_array_stays_on_one_line_whatever_its_width() {
    let long = "x".repeat(130);
    let array = Expression::Array {
        layout: seampact_code_model::ArrayLayout::Inline,
        entries: vec![
            seampact_code_model::ArrayEntry::keyed(dumped("a"), dumped(&long)),
            seampact_code_model::ArrayEntry::listed(Expression::Integer(1)),
        ],
    };

    assert_eq!(
        print_expression(&array, &PHP),
        format!("['a' => '{long}', 1]")
    );
}

#[test]
fn an_append_target_is_the_array_with_empty_brackets() {
    let append = Expression::Append(Box::new(variable("implementing")));

    assert_eq!(print_expression(&append, &PHP), "$implementing[]");
}
