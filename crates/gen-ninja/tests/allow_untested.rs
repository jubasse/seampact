//! The entry's `allowUntested` units are accepted by the generated Django boundary beside the
//! tested ones.

use seampact_gen_ninja::NINJA;
use seampact_target::{ArtefactSet, GenerateRequest, Generator};
use seampact_target_testing::{TestResult, file_text, reference_ir};

const BOUNDARY_PATH: &str = "django.py";
const DJANGO_TESTED: &str = "accepted=(\"5\", \"6\")";
const DJANGO_WITH_UNTESTED: &str = "accepted=(\"5\", \"6\", \"7\")";

fn boundary(allow_untested: &[String]) -> TestResult<String> {
    let ir = reference_ir("tasks")?;
    let defaults = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let generated = Generator::generate(
        &NINJA,
        &GenerateRequest::new(&ir)
            .with_artefacts(&defaults)
            .with_allow_untested(allow_untested),
    )?;

    file_text(&generated, BOUNDARY_PATH)
}

#[test]
fn an_allow_untested_unit_is_accepted_beside_the_tested_ones() -> TestResult {
    let tested_only = boundary(&[])?;
    let with_untested = boundary(&["django@7".to_owned()])?;

    assert!(tested_only.contains(DJANGO_TESTED), "{tested_only}");
    assert!(
        with_untested.contains(DJANGO_WITH_UNTESTED),
        "{with_untested}"
    );

    Ok(())
}
