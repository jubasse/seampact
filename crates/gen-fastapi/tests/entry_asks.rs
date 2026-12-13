//! What the entry's `frameworkDocs` and `allowUntested` change in the placement of the `fastapi` target.

use seampact_gen_fastapi::FASTAPI;
use seampact_target::{ArtefactSet, FrameworkDocs, GenerateRequest, Generator};
use seampact_target_testing::{TestResult, file_text, reference_ir};

const PLACEMENT_PATH: &str = "fastapi.py";
const FRAMEWORK_DOCS_OFF: &str = "framework_docs=_runtime.FrameworkDocs.OFF,";
const FASTAPI_ACCEPTED_TESTED: &str =
    "package=\"fastapi\", unit=_runtime.VersionUnit.MINOR, accepted=(\"0.162\",)";
const FASTAPI_ACCEPTED_WITH_UNTESTED: &str =
    "package=\"fastapi\", unit=_runtime.VersionUnit.MINOR, accepted=(\"0.162\", \"0.200\")";

fn placement(framework_docs: FrameworkDocs, allow_untested: &[String]) -> TestResult<String> {
    let ir = reference_ir("tasks")?;
    let defaults = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let generated = Generator::generate(
        &FASTAPI,
        &GenerateRequest::new(&ir)
            .with_artefacts(&defaults)
            .with_framework_docs(Some(framework_docs))
            .with_allow_untested(allow_untested),
    )?;

    file_text(&generated, PLACEMENT_PATH)
}

#[test]
fn framework_docs_off_switches_the_framework_document_off() -> TestResult {
    let kept = placement(FrameworkDocs::Keep, &[])?;
    let off = placement(FrameworkDocs::Off, &[])?;

    assert!(!kept.contains(FRAMEWORK_DOCS_OFF), "{kept}");
    assert!(off.contains(FRAMEWORK_DOCS_OFF), "{off}");

    Ok(())
}

#[test]
fn an_allow_untested_unit_is_accepted_beside_the_tested_ones() -> TestResult {
    let tested_only = placement(FrameworkDocs::Keep, &[])?;
    let with_untested = placement(FrameworkDocs::Keep, &["fastapi@0.200".to_owned()])?;

    assert!(
        tested_only.contains(FASTAPI_ACCEPTED_TESTED),
        "{tested_only}"
    );
    assert!(
        with_untested.contains(FASTAPI_ACCEPTED_WITH_UNTESTED),
        "{with_untested}"
    );

    Ok(())
}
