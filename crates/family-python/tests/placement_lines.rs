//! The placement pieces over the reference contracts, each found in the `fastapi.py` the 1.x
//! `FastAPI` generator wrote for the tasks-devices api.

use std::fs;

use seampact_code_model::{
    Argument, CallSplit, Expression, Item, PYTHON, SourceFile, Statement, TypeUse,
    print_source_file, print_statements,
};
use seampact_family_python::{
    OperationTypesLayout, add_operation_call, api_layout, credentials_types,
    operation_types_arguments, tuple_literal, unexpected_error_listener,
};
use seampact_plan::server_forms::{KeptFormsRequest, Refusals, plan_kept_forms};
use seampact_target::TargetId;
use seampact_target_testing::{TestResult, reference_ir};

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/fastapi/tasks-devices/generated/api/fastapi.py"
);
const RUNTIME: &str = "_runtime";

fn devices_layout() -> TestResult<OperationTypesLayout> {
    let ir = reference_ir("tasksDevices")?;
    let target = TargetId::new("fastapi");
    let kept = plan_kept_forms(
        &ir,
        &KeptFormsRequest {
            target,
            releases: &[],
        },
    )?
    .plan;

    Ok(api_layout(&ir, &kept, &mut Refusals::new(target))?)
}

#[test]
fn the_credentials_argument_is_the_one_x_dictionary() -> TestResult {
    let layout = devices_layout()?;
    let placement = Statement::Declare {
        name: "PLACEMENT".to_owned(),
        type_use: TypeUse::named("_typing.Final"),
        value: Expression::SplitCall {
            callee: Box::new(Expression::Name("_runtime.ApiPlacement".to_owned())),
            arguments: vec![credentials_types(RUNTIME, &layout)],
            split: CallSplit::Explode,
        },
    };
    let printed = print_statements(&[placement], 0, &PYTHON);
    let credentials: Vec<&str> = printed
        .lines()
        .skip(1)
        .filter(|line| *line != ")")
        .collect();
    let oracle = fs::read_to_string(ORACLE)?;

    assert_eq!(credentials.len(), 3, "{printed}");
    assert!(
        oracle.contains(&format!("{}\n", credentials.join("\n"))),
        "{printed}"
    );

    Ok(())
}

#[test]
fn the_listener_protocol_and_the_operation_call_are_the_one_x_lines() -> TestResult {
    let layout = devices_layout()?;
    let oracle = fs::read_to_string(ORACLE)?;
    let listener = SourceFile {
        items: vec![Item::Declaration(unexpected_error_listener(
            "tasksDevices",
            "_hooks",
            &layout,
        ))],
        ..SourceFile::default()
    };
    let types = operation_types_arguments(&layout, "status", None)?;
    let call = add_operation_call(
        RUNTIME,
        vec![
            Argument::positional(Expression::Name("binding".to_owned())),
            Argument::positional(Expression::StringLiteral("status".to_owned())),
            Argument::positional(Expression::Name("handlers.devices".to_owned())),
            Argument::positional(Expression::Name("_call_status".to_owned())),
        ],
        types,
    );

    assert!(oracle.contains(&print_source_file(&listener, &PYTHON)));
    assert!(oracle.contains(&print_statements(&[call], 1, &PYTHON)));

    Ok(())
}

#[test]
fn a_tuple_of_strings_keeps_the_comma_of_a_single_item() {
    let one = Statement::Expression(tuple_literal(&["GET"]));
    let two = Statement::Expression(tuple_literal(&["GET", "HEAD"]));

    assert_eq!(print_statements(&[one], 0, &PYTHON), "(\"GET\",)\n");
    assert_eq!(
        print_statements(&[two], 0, &PYTHON),
        "(\"GET\", \"HEAD\")\n"
    );
}
