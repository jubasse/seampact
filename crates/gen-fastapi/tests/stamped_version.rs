//! The version the generated code is stamped with, which the Python runtime's boot check compares.

use seampact_gen_fastapi::FASTAPI;
use seampact_target::{ArtefactSet, GENERATOR_VERSION, GenerateRequest, Generator};
use seampact_target_testing::{TestResult, file_text, reference_ir};

const CONTRACT_PATH: &str = "contract.py";
const PLACEMENT_PATH: &str = "fastapi.py";

#[test]
fn the_generated_code_carries_the_version_of_the_generator() -> TestResult {
    let ir = reference_ir("tasks")?;
    let defaults = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let generated = Generator::generate(
        &FASTAPI,
        &GenerateRequest::new(&ir).with_artefacts(&defaults),
    )?;
    let contract = file_text(&generated, CONTRACT_PATH)?;
    let placement = file_text(&generated, PLACEMENT_PATH)?;

    assert!(
        contract.contains(&format!("generated_by=\"{GENERATOR_VERSION}\"")),
        "{contract}"
    );
    assert!(
        placement.contains(&format!(
            "GENERATED_BY: _typing.Final = \"{GENERATOR_VERSION}\""
        )),
        "{placement}"
    );

    Ok(())
}
