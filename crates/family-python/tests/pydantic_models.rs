//! The schemas module over the reference contracts, compared with the `schemas.py` the 1.x
//! `FastAPI` generator wrote for them (the native oracle trees).

use std::fs;

use seampact_code_model::{PYTHON, print_source_file};
use seampact_family_python::{
    RulesMode, api_layout, api_names, pydantic_schemas_module, with_input_schemas,
};
use seampact_plan::server_forms::{KeptFormsRequest, Refusals, plan_kept_forms};
use seampact_target::TargetId;
use seampact_target_testing::{TestResult, reference_ir};

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/fastapi"
);
const GENERATED_HEADER_LINE: usize = 1;

fn assert_schemas_match(api: &str, oracle_case: &str, rules: RulesMode) -> TestResult {
    let ir = reference_ir(api)?;
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let kept = plan_kept_forms(
        &ir,
        &KeptFormsRequest {
            target: TargetId::new("fastapi"),
            releases: &[],
        },
    )?
    .plan;
    let layout = api_layout(&ir, &kept, &mut refusals)?;
    let ir = with_input_schemas(&ir, &layout);
    let names = api_names(&ir, &mut refusals)?;
    let file = pydantic_schemas_module(&ir, &names, rules, &mut refusals)?;
    let expected = fs::read_to_string(format!("{ORACLE}/{oracle_case}/generated/api/schemas.py"))?;
    let body: Vec<&str> = expected.lines().skip(GENERATED_HEADER_LINE).collect();

    assert!(refusals.is_empty(), "{:?}", refusals.into_refusals());
    assert_eq!(
        print_source_file(&file, &PYTHON),
        format!("{}\n", body.join("\n")),
        "schemas of {api}"
    );

    Ok(())
}

#[test]
fn the_schemas_of_the_reference_apis_are_the_one_x_modules() -> TestResult {
    let cases = [
        ("tasks", "tasks"),
        ("tasksDevices", "tasks-devices"),
        ("tasksService", "tasks-service"),
        ("tasksServiceWrites", "tasks-service-writes"),
        ("tasksSplitSort", "tasks-split-sort"),
        ("tasksOptionalAuth", "tasks-optional-auth"),
        ("tasksResponses", "tasks-responses"),
        ("tasksAbsoluteUrls", "tasks-absolute-urls"),
    ];

    for (api, oracle_case) in cases {
        assert_schemas_match(api, oracle_case, RulesMode::Native)?;
    }

    Ok(())
}

#[test]
fn the_runtime_validators_replace_the_field_constraints_under_consistent_rules() -> TestResult {
    assert_schemas_match(
        "tasks",
        "rules-seampact-consistent",
        RulesMode::SeampactConsistent,
    )
}
