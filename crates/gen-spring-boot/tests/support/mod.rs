//! The reference contract, its layout and the oracle files the Spring builders are compared with.

#![allow(dead_code, reason = "each test binary uses part of the shared helpers")]

use std::fs;

use seampact_code_model::{JAVA, identity_of, principal_schema, print_source_file};
use seampact_gen_spring_boot::{GeneratedType, SpringLayout};
use seampact_ir::ContractIr;
use seampact_plan::server_forms::{KeptForms, KeptFormsRequest, Refusals, plan_kept_forms};
use seampact_target::TargetId;
use seampact_target_testing::{TestResult, reference_ir};

pub const PACKAGE: &str = "com.example.api";

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/spring-boot"
);
const REFERENCE_TREE: &str = "tasks";
const GENERATED_HEADER_LINES: usize = 1;
const TARGET: TargetId = TargetId::new("spring-boot");

/// The `tasks` reference contract and the forms its operations keep.
pub struct Reference {
    pub ir: ContractIr,
    pub kept: KeptForms,
}

pub fn reference() -> TestResult<Reference> {
    reference_of(reference_ir("tasks")?)
}

/// `ir` and the forms its operations keep.
pub fn reference_of(ir: ContractIr) -> TestResult<Reference> {
    let mut kept = plan_kept_forms(
        &ir,
        &KeptFormsRequest {
            target: TARGET,
            releases: &[],
        },
    )?
    .plan;

    // The Spring target also keeps the principal schema of each identity a kept operation reads,
    // which the shared plan leaves to the PHP identity module.
    for kept_operation in &kept.operations {
        let principal = ir
            .operations
            .get(kept_operation.index)
            .and_then(identity_of)
            .and_then(|identity| principal_schema(&ir, identity))
            .cloned();

        if let Some(schema) = principal.filter(|schema| !kept.objects.contains(schema)) {
            kept.objects.push(schema);
        }
    }

    Ok(Reference { ir, kept })
}

/// The layout of the reference contract under [`PACKAGE`], with no refusal.
pub fn layout(reference: &Reference) -> TestResult<SpringLayout<'_>> {
    let mut refusals = Refusals::new(TARGET);
    let layout = SpringLayout::new(&reference.ir, &reference.kept, PACKAGE, &mut refusals)?;

    assert_eq!(refusals.into_refusals(), Vec::new(), "layout refusals");

    Ok(layout)
}

/// A fresh set of refusals for a builder under test.
pub fn refusals() -> Refusals {
    Refusals::new(TARGET)
}

/// The oracle text of the class `class_name` of the reference tree, without its generated header
/// line.
pub fn oracle_text(class_name: &str) -> TestResult<String> {
    oracle_text_in(REFERENCE_TREE, class_name)
}

/// The oracle text of the class `class_name` in the oracle tree `tree`, without its generated
/// header line.
pub fn oracle_text_in(tree: &str, class_name: &str) -> TestResult<String> {
    let relative = class_name.replace('.', "/");
    let text = fs::read_to_string(format!("{ORACLE}/{tree}/src/main/java/api/{relative}.java"))?;

    Ok(text
        .split_inclusive('\n')
        .skip(GENERATED_HEADER_LINES)
        .collect())
}

/// Prints `generated` and compares it with the oracle file of its class.
pub fn assert_prints_as_oracle(generated: &GeneratedType) -> TestResult {
    assert_prints_as_oracle_in(REFERENCE_TREE, generated)
}

/// Prints `generated` and compares it with the file of its class in the oracle tree `tree`.
pub fn assert_prints_as_oracle_in(tree: &str, generated: &GeneratedType) -> TestResult {
    let printed = print_source_file(&generated.source_file, &JAVA);

    assert_eq!(
        printed,
        oracle_text_in(tree, &generated.class_name)?,
        "{tree}: {}",
        generated.class_name
    );

    Ok(())
}
