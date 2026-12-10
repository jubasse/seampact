//! The `deadline` property of a request class, compared with the one the 1.x `FastAPI`
//! generator wrote, and the refusals of a deadline header it cannot read.

use std::fs;

use seampact_code_model::{
    Declaration, DeclarationKind, Item, Member, PYTHON, SourceFile, print_source_file,
};
use seampact_family_python::deadline_addition;
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetId};
use seampact_target_testing::{TestResult, operation_named, reference_ir, reference_ir_with};

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/fastapi/tasks-service/generated/api/operations.py"
);
const PROPERTY_START: &str = "    @property\n    def deadline";
const PROPERTY_END: &str = "self.input.headers.x_deadline)\n";

#[test]
fn the_deadline_property_is_the_one_x_property() -> TestResult {
    let ir = reference_ir("tasksService")?;
    let operation = operation_named(&ir, "getTask")?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let addition = deadline_addition(operation, &IrLocation::root(), &mut refusals)?
        .ok_or("the operation reads a deadline header")?;
    let class = SourceFile {
        items: vec![Item::Declaration(Declaration {
            kind: DeclarationKind::Class,
            name: "Request".to_owned(),
            doc: Vec::new(),
            attributes: Vec::new(),
            visibility: None,
            modifiers: Vec::new(),
            extends: Vec::new(),
            implements: Vec::new(),
            permits: Vec::new(),
            members: addition.methods.into_iter().map(Member::Method).collect(),
        })],
        ..SourceFile::default()
    };
    let oracle = fs::read_to_string(ORACLE)?;
    let (_, after_start) = oracle
        .split_once(PROPERTY_START)
        .ok_or("no deadline property")?;
    let (inside, _) = after_start
        .split_once(PROPERTY_END)
        .ok_or("no property end")?;
    let property = format!("{PROPERTY_START}{inside}{PROPERTY_END}");

    assert!(refusals.is_empty());
    assert_eq!(addition.imports.len(), 1);
    assert_eq!(
        addition.imports[0].path,
        "seampact.codegen.runtime.deadline"
    );
    assert_eq!(
        print_source_file(&class, &PYTHON),
        format!("class Request:\n{property}")
    );

    Ok(())
}

#[test]
fn an_operation_with_no_deadline_header_gains_nothing() -> TestResult {
    let ir = reference_ir("tasks")?;
    let operation = operation_named(&ir, "listChannels")?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));

    assert_eq!(
        deadline_addition(operation, &IrLocation::root(), &mut refusals)?,
        None
    );
    assert!(refusals.is_empty());

    Ok(())
}

#[test]
fn a_deadline_header_that_is_no_header_parameter_is_refused() -> TestResult {
    let ir = reference_ir_with("tasksService", |document| {
        let operations = document
            .get_mut("operations")
            .and_then(|operations| operations.as_array_mut())
            .ok_or("no operations")?;

        for operation in operations {
            if operation.get("deadlineHeader").is_some() {
                operation["deadlineHeader"] = "X-Missing".into();
            }
        }

        Ok(())
    })?;
    let operation = operation_named(&ir, "getTask")?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));

    assert_eq!(
        deadline_addition(operation, &IrLocation::root(), &mut refusals)?,
        None
    );

    let found = refusals.into_refusals();

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, "deadline.header.missing");
    assert_eq!(
        found[0].message,
        "The deadline header 'X-Missing' of operation 'getTask' is not one of its header parameters."
    );

    Ok(())
}
