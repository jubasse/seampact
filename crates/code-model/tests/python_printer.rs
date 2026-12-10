//! The Python printer rules of the 1.x `printer.py`: data literals, signatures split as ruff
//! splits them, f-strings, type aliases, generators and `from` imports. Each expected text is
//! what `printer.py` wrote for the same input.

use seampact_code_model::{
    Argument, Declaration, DeclarationKind, Expression, Import, ImportKind, InterpolatedPart, Item,
    Member, Method, Modifier, PYTHON, Parameter, SourceFile, Statement, TypeUse, print_source_file,
};
use seampact_json::{JsonNumber, JsonValue};

const LONG_TEXT_SEGMENT: &str = "segment/of/a/path";

fn lines(text: &[&str]) -> String {
    format!("{}\n", text.join("\n"))
}

fn number(text: &str) -> JsonValue {
    // A text that is no finite number reads as null and fails the comparison of the test.
    JsonNumber::from_json_text(text).map_or(JsonValue::Null, JsonValue::Number)
}

fn parameter(name: &str, type_text: Option<&str>) -> Parameter {
    Parameter {
        name: name.to_owned(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        type_use: type_text.map(TypeUse::named),
        default: None,
    }
}

fn method(
    name: &str,
    parameters: Vec<Parameter>,
    returns: &str,
    body: Option<Vec<Statement>>,
) -> Method {
    Method {
        name: name.to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        parameters,
        returns: Some(TypeUse::named(returns)),
        throws: Vec::new(),
        default_value: None,
        body,
    }
}

fn class_with(name: &str, members: Vec<Member>) -> SourceFile {
    SourceFile {
        items: vec![Item::Declaration(Declaration {
            kind: DeclarationKind::Class,
            name: name.to_owned(),
            doc: Vec::new(),
            attributes: Vec::new(),
            visibility: None,
            modifiers: Vec::new(),
            extends: Vec::new(),
            implements: Vec::new(),
            permits: Vec::new(),
            members,
        })],
        ..SourceFile::default()
    }
}

#[test]
fn a_data_literal_is_one_item_per_line_and_a_long_string_is_cut_after_a_space_or_a_slash() {
    let long = format!("{} end", [LONG_TEXT_SEGMENT; 12].join(" "));
    let value = JsonValue::object([
        ("api", JsonValue::text("tasks")),
        ("empty", JsonValue::object([])),
        ("none", JsonValue::Array(Vec::new())),
        (
            "items",
            JsonValue::Array(vec![
                number("1"),
                number("2.5"),
                JsonValue::Bool(true),
                JsonValue::Null,
                JsonValue::text("a'b"),
            ]),
        ),
        (
            "nested",
            JsonValue::object([(
                "k",
                JsonValue::Array(vec![
                    JsonValue::text("x"),
                    JsonValue::object([("y", number("1e-7"))]),
                ]),
            )]),
        ),
        ("long", JsonValue::text(&long)),
        ("big", number("1e16")),
        ("small", number("0.0001")),
        ("neg", number("-3")),
    ]);
    let contract = Statement::Declare {
        name: "CONTRACT".to_owned(),
        type_use: TypeUse::named("_typing.Final"),
        value: Expression::NewOnePerLine {
            class: "_contract.ApiContract".to_owned(),
            arguments: vec![Argument {
                name: Some("ir_view".to_owned()),
                value: Expression::Data(value),
            }],
        },
    };
    let file = SourceFile {
        items: vec![Item::Script(vec![contract])],
        ..SourceFile::default()
    };

    assert_eq!(
        print_source_file(&file, &PYTHON),
        lines(&[
            "CONTRACT: _typing.Final = _contract.ApiContract(",
            "    ir_view={",
            "        \"api\": \"tasks\",",
            "        \"empty\": {},",
            "        \"none\": [],",
            "        \"items\": [",
            "            1,",
            "            2.5,",
            "            True,",
            "            None,",
            "            \"a'b\",",
            "        ],",
            "        \"nested\": {",
            "            \"k\": [",
            "                \"x\",",
            "                {",
            "                    \"y\": 1e-07,",
            "                },",
            "            ],",
            "        },",
            "        \"long\": (",
            "            \"segment/of/a/path segment/of/a/path segment/of/a/path segment/of/a/path segment/of/a/path segment/of/a/\"",
            "            \"path segment/of/a/path segment/of/a/path segment/of/a/path segment/of/a/path segment/of/a/path segment/of/\"",
            "            \"a/path end\"",
            "        ),",
            "        \"big\": 1e+16,",
            "        \"small\": 0.0001,",
            "        \"neg\": -3,",
            "    },",
            ")",
        ])
    );
}

fn factory_printed(parameters: Vec<Parameter>) -> String {
    let mut factory = method(
        "factory",
        parameters,
        "_typing.Self",
        Some(vec![Statement::Return(None)]),
    );

    // A static method has no receiver; its first parameter is the `cls` of a class method.
    factory.modifiers = vec![Modifier::Static];

    let printed = print_source_file(
        &class_with("Errors", vec![Member::Method(factory)]),
        &PYTHON,
    );

    printed
        .lines()
        .skip(1)
        .take_while(|line| !line.contains("return"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_signature_is_split_as_ruff_splits_it() {
    let hugged = factory_printed(vec![
        parameter("cls", None),
        parameter("params", Some(&"Z".repeat(40))),
        parameter("other", Some(&"W".repeat(40))),
    ]);
    let exploded = factory_printed(vec![
        parameter("cls", None),
        parameter("params", Some(&"Z".repeat(50))),
        parameter("other", Some(&"W".repeat(60))),
    ]);

    assert_eq!(
        hugged,
        lines(&[
            "    def factory(",
            "        cls, params: ZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZ, other: WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
            "    ) -> _typing.Self:",
        ])
        .trim_end()
    );
    assert_eq!(
        exploded,
        lines(&[
            "    def factory(",
            "        cls,",
            "        params: ZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZ,",
            "        other: WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW,",
            "    ) -> _typing.Self:",
        ])
        .trim_end()
    );
}

#[test]
fn a_protocol_method_without_a_body_ends_with_an_ellipsis_and_keeps_the_slash_marker() {
    let handle = method(
        "method",
        vec![parameter("request", Some("R")), parameter("/", None)],
        "X | _abc.Awaitable[X]",
        None,
    );

    assert_eq!(
        print_source_file(
            &class_with("Endpoints", vec![Member::Method(handle)]),
            &PYTHON
        ),
        lines(&[
            "class Endpoints:",
            "    def method(self, request: R, /) -> X | _abc.Awaitable[X]: ...",
        ])
    );
}

#[test]
fn a_type_alias_an_f_string_and_a_generator_print_as_python_writes_them() {
    let repr_line = Expression::Interpolated(vec![
        InterpolatedPart::Text("Task(title=".to_owned()),
        InterpolatedPart::Repr(Expression::Member {
            target: Box::new(Expression::This),
            name: "title".to_owned(),
        }),
        InterpolatedPart::Text(")".to_owned()),
    ]);
    let rich = method(
        "__rich_repr__",
        Vec::new(),
        "_abc.Iterator[tuple[str, object]]",
        Some(vec![Statement::Yield(vec![
            Expression::StringLiteral("title".to_owned()),
            Expression::Member {
                target: Box::new(Expression::This),
                name: "title".to_owned(),
            },
        ])]),
    );
    let repr = method(
        "__repr__",
        Vec::new(),
        "str",
        Some(vec![Statement::Return(Some(repr_line))]),
    );
    let mut file = class_with("Task", vec![Member::Method(repr), Member::Method(rich)]);

    file.items.push(Item::Script(vec![Statement::TypeAlias {
        name: "TaskResult".to_owned(),
        alternatives: vec![TypeUse::named("Task"), TypeUse::named("TaskErrors")],
    }]));

    assert_eq!(
        print_source_file(&file, &PYTHON),
        lines(&[
            "class Task:",
            "    def __repr__(self) -> str:",
            "        return f\"Task(title={self.title!r})\"",
            "",
            "    def __rich_repr__(self) -> _abc.Iterator[tuple[str, object]]:",
            "        yield \"title\", self.title",
            "",
            "",
            "type TaskResult = Task | TaskErrors",
        ])
    );
}

#[test]
fn names_of_one_module_share_a_from_statement_that_is_parenthesised_past_the_width() {
    let member = |name: &str| Import {
        path: format!(".operations.{name}"),
        alias: None,
        kind: ImportKind::Member,
    };
    let few = SourceFile {
        import_groups: vec![vec![member("TASKS"), member("Task")]],
        ..SourceFile::default()
    };
    let long_name = "A".repeat(70);
    let many = SourceFile {
        import_groups: vec![vec![member(&long_name), member(&"B".repeat(70))]],
        ..SourceFile::default()
    };

    assert_eq!(
        print_source_file(&few, &PYTHON),
        "from .operations import TASKS, Task\n"
    );
    assert_eq!(
        print_source_file(&many, &PYTHON),
        format!(
            "from .operations import (\n    {long_name},\n    {},\n)\n",
            "B".repeat(70)
        )
    );
}

#[test]
fn a_class_docstring_is_followed_by_one_blank_line_before_its_members() {
    let mut file = class_with(
        "Page",
        vec![Member::Method(method(
            "size",
            Vec::new(),
            "int",
            Some(vec![Statement::Return(None)]),
        ))],
    );

    if let Some(Item::Declaration(declaration)) = file.items.first_mut() {
        declaration.doc = vec!["One page.".to_owned()];
    }

    assert_eq!(
        print_source_file(&file, &PYTHON),
        lines(&[
            "class Page:",
            "    \"\"\"One page.\"\"\"",
            "",
            "    def size(self) -> int:",
            "        return",
        ])
    );
}
