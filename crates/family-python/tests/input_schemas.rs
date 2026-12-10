//! The input parts of the reference contracts, compared with the classes the 1.x `FastAPI`
//! generator wrote for them (the native oracle trees).

use std::fs;

use seampact_family_python::{
    INPUT_PARTS, OperationTypeNames, OperationTypesLayout, PROOFS_PART, api_names, input_schema_id,
    proof_models, with_input_schemas,
};
use seampact_ir::{ContractIr, Schema};
use seampact_plan::server_forms::Refusals;
use seampact_target::TargetId;
use seampact_target_testing::{TestResult, reference_ir};

use indexmap::IndexMap;

const ORACLE_SCHEMAS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/fastapi/tasks/generated/api/schemas.py"
);

fn layout_keeping_every_operation(ir: &ContractIr) -> OperationTypesLayout {
    let operations: IndexMap<String, OperationTypeNames> = ir
        .operations
        .iter()
        .map(|operation| {
            (
                operation.id.as_str().to_owned(),
                OperationTypeNames {
                    method: String::new(),
                    request: String::new(),
                    input: String::new(),
                    result: String::new(),
                    errors: String::new(),
                    responses: IndexMap::new(),
                    page: None,
                    scopes: None,
                    endpoints: String::new(),
                    owner_attribute: String::new(),
                },
            )
        })
        .collect();

    OperationTypesLayout {
        contract_error: String::new(),
        error_classes: IndexMap::new(),
        error_factories: IndexMap::new(),
        operations,
        credentials: IndexMap::new(),
    }
}

#[test]
fn every_input_part_class_is_a_class_of_the_one_x_schemas() -> TestResult {
    let ir = reference_ir("tasks")?;
    let layout = layout_keeping_every_operation(&ir);
    let copy = with_input_schemas(&ir, &layout);
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let names = api_names(&copy, &mut refusals)?;
    let oracle = fs::read_to_string(ORACLE_SCHEMAS)?;
    let mut parts_seen = 0;

    for operation in &ir.operations {
        for (part, role) in INPUT_PARTS {
            let id = input_schema_id(operation.id.as_str(), part);
            let Some(Schema::Object(object)) = copy.schemas.get(id.as_str()) else {
                continue;
            };

            let class = names.schema_classes.get(&id);

            assert_eq!(object.name.role, role, "role of {id}");
            assert!(
                class.is_some_and(|class| oracle.contains(&format!("class {class}("))),
                "{id} is written as {class:?}"
            );

            parts_seen += 1;
        }
    }

    assert!(parts_seen > 0, "the tasks api has parameters");

    Ok(())
}

#[test]
fn an_operation_outside_the_layout_gets_no_input_schema() -> TestResult {
    let ir = reference_ir("tasks")?;
    let mut layout = layout_keeping_every_operation(&ir);

    layout.operations.clear();

    let copy = with_input_schemas(&ir, &layout);

    assert_eq!(copy.schemas.len(), ir.schemas.len());

    Ok(())
}

#[test]
fn the_proofs_class_of_the_tasks_api_is_the_one_x_class() -> TestResult {
    let ir = reference_ir("tasks")?;
    let layout = layout_keeping_every_operation(&ir);
    let copy = with_input_schemas(&ir, &layout);
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let names = api_names(&copy, &mut refusals)?;
    let models = proof_models(&layout, &names);
    let oracle = fs::read_to_string(ORACLE_SCHEMAS)?;

    assert!(!models.is_empty(), "the tasks api has a rule proof");

    for (operation_id, class) in &models {
        assert!(
            oracle.contains(&format!("class {class}(")),
            "{operation_id} writes {class}"
        );
        assert!(
            names
                .schema_classes
                .contains_key(&input_schema_id(operation_id, PROOFS_PART)),
        );
    }

    assert_eq!(INPUT_PARTS.len(), 3);

    Ok(())
}
