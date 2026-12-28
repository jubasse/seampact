//! The Python layouts ruff gives a call that does not fit one line and a dictionary one entry
//! per line. Each expected text is lines of a 1.x generated `FastAPI` placement.

use seampact_code_model::{
    Argument, CallSplit, Expression, PYTHON, Statement, TypeUse, print_statements,
};

fn name(text: &str) -> Expression {
    Expression::Name(text.to_owned())
}

fn text(value: &str) -> Expression {
    Expression::StringLiteral(value.to_owned())
}

fn named(argument: &str, value: Expression) -> Argument {
    Argument {
        name: Some(argument.to_owned()),
        value,
    }
}

fn types_call(arguments: Vec<Argument>) -> Expression {
    Expression::SplitCall {
        callee: Box::new(name("_runtime.OperationTypes")),
        arguments,
        split: CallSplit::HugOrExplode,
    }
}

fn response(status: i64, class: &str) -> Expression {
    Expression::Tuple(vec![Expression::Integer(status), name(class)])
}

fn add_operation(operation: &str, owner: &str, types: Vec<Argument>) -> Statement {
    Statement::Expression(Expression::SplitCall {
        callee: Box::new(name("_runtime.add_operation")),
        arguments: vec![
            Argument::positional(name("binding")),
            Argument::positional(text(operation)),
            Argument::positional(name(&format!("handlers.{owner}"))),
            Argument::positional(name("_call_operation")),
            Argument::positional(types_call(types)),
        ],
        split: CallSplit::Explode,
    })
}

fn printed_at_one_indent(statement: Statement) -> String {
    print_statements(&[statement], 1, &PYTHON)
}

#[test]
fn an_operation_whose_types_fit_one_line_keeps_them_on_one_line() {
    let types = vec![
        named("request", name("HealthRequest")),
        named(
            "responses",
            Expression::Tuple(vec![response(200, "HealthResponse200")]),
        ),
        named("errors", name("HealthErrors")),
    ];

    assert_eq!(
        printed_at_one_indent(add_operation("health", "app", types)),
        concat!(
            "    _runtime.add_operation(\n",
            "        binding,\n",
            "        \"health\",\n",
            "        handlers.app,\n",
            "        _call_operation,\n",
            "        _runtime.OperationTypes(request=HealthRequest, responses=((200, HealthResponse200),), errors=HealthErrors),\n",
            "    )\n",
        )
    );
}

#[test]
fn types_that_do_not_fit_are_hugged_then_one_per_line() {
    let hugged = vec![
        named("request", name("ListChannelsRequest")),
        named(
            "responses",
            Expression::Tuple(vec![response(200, "ListChannelsResponse200")]),
        ),
        named("errors", name("ListChannelsErrors")),
    ];
    let exploded = vec![
        named("request", name("GetPreferencesRequest")),
        named(
            "responses",
            Expression::Tuple(vec![
                response(200, "GetPreferencesResponse200"),
                response(304, "GetPreferencesResponse304"),
            ]),
        ),
        named("errors", name("GetPreferencesErrors")),
    ];

    assert_eq!(
        printed_at_one_indent(add_operation("listChannels", "channels", hugged)),
        concat!(
            "    _runtime.add_operation(\n",
            "        binding,\n",
            "        \"listChannels\",\n",
            "        handlers.channels,\n",
            "        _call_operation,\n",
            "        _runtime.OperationTypes(\n",
            "            request=ListChannelsRequest, responses=((200, ListChannelsResponse200),), errors=ListChannelsErrors\n",
            "        ),\n",
            "    )\n",
        )
    );
    assert_eq!(
        printed_at_one_indent(add_operation("getPreferences", "preferences", exploded)),
        concat!(
            "    _runtime.add_operation(\n",
            "        binding,\n",
            "        \"getPreferences\",\n",
            "        handlers.preferences,\n",
            "        _call_operation,\n",
            "        _runtime.OperationTypes(\n",
            "            request=GetPreferencesRequest,\n",
            "            responses=((200, GetPreferencesResponse200), (304, GetPreferencesResponse304)),\n",
            "            errors=GetPreferencesErrors,\n",
            "        ),\n",
            "    )\n",
        )
    );
}

#[test]
fn a_dictionary_argument_is_written_one_entry_per_line_even_when_it_is_short() {
    let credentials = Expression::DictionaryOnePerLine(vec![(
        text("device"),
        Expression::SplitCall {
            callee: Box::new(name("_runtime.CredentialsType")),
            arguments: vec![
                Argument::positional(name("DeviceCredentials")),
                Argument::positional(Expression::Map(vec![(
                    text("deviceToken"),
                    text("device_token"),
                )])),
            ],
            split: CallSplit::HugOrExplode,
        },
    )]);
    let placement = Statement::Declare {
        name: "PLACEMENT".to_owned(),
        type_use: TypeUse::named("_typing.Final"),
        value: Expression::SplitCall {
            callee: Box::new(name("_runtime.ApiPlacement")),
            arguments: vec![
                named("api", text("tasksDevices")),
                named("credentials", credentials),
                named("empty", Expression::DictionaryOnePerLine(Vec::new())),
            ],
            split: CallSplit::Explode,
        },
    };

    assert_eq!(
        print_statements(&[placement], 0, &PYTHON),
        concat!(
            "PLACEMENT: _typing.Final = _runtime.ApiPlacement(\n",
            "    api=\"tasksDevices\",\n",
            "    credentials={\n",
            "        \"device\": _runtime.CredentialsType(DeviceCredentials, {\"deviceToken\": \"device_token\"}),\n",
            "    },\n",
            "    empty={},\n",
            ")\n",
        )
    );
}

#[test]
fn a_tuple_of_one_item_keeps_its_comma() {
    let one = Statement::Expression(Expression::Tuple(vec![text("a")]));
    let two = Statement::Expression(Expression::Tuple(vec![text("a"), text("b")]));

    assert_eq!(print_statements(&[one], 0, &PYTHON), "(\"a\",)\n");
    assert_eq!(print_statements(&[two], 0, &PYTHON), "(\"a\", \"b\")\n");
}

fn routes_assignment(path: &str) -> Statement {
    Statement::Expression(Expression::SplitCall {
        callee: Box::new(name("_runtime.Placement")),
        arguments: vec![
            named(
                "routes",
                Expression::TupleOnePerLine(vec![Expression::SplitCall {
                    callee: Box::new(name("_runtime.OperationRoute")),
                    arguments: vec![Argument::positional(text(path))],
                    split: CallSplit::Explode,
                }]),
            ),
            named("error_base", name(&"E".repeat(80))),
        ],
        split: CallSplit::Explode,
    })
}

#[test]
fn a_tuple_of_one_item_that_fits_is_joined_as_ruff_joins_it() {
    assert_eq!(
        printed_at_one_indent(routes_assignment("/tasks")),
        format!(
            concat!(
                "    _runtime.Placement(\n",
                "        routes=(_runtime.OperationRoute(\"/tasks\"),),\n",
                "        error_base={error_base},\n",
                "    )\n",
            ),
            error_base = "E".repeat(80)
        )
    );
}

#[test]
fn a_tuple_of_one_item_that_does_not_fit_keeps_it_on_its_own_line() {
    let path = "/tasks".repeat(13);

    assert_eq!(
        printed_at_one_indent(routes_assignment(&path)),
        format!(
            concat!(
                "    _runtime.Placement(\n",
                "        routes=(\n",
                "            _runtime.OperationRoute(\"{path}\"),\n",
                "        ),\n",
                "        error_base={error_base},\n",
                "    )\n",
            ),
            error_base = "E".repeat(80),
            path = path
        )
    );
}
