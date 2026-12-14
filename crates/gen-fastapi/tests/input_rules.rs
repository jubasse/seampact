//! What the entry's `inputRules` option changes in the placement of the `fastapi` target: the
//! `input_rules` keyword of `bind_<api>()` and its argument to `api_binding`, and nothing when off.

use seampact_gen_fastapi::FASTAPI;
use seampact_json::JsonValue;
use seampact_target::{ArtefactSet, GenerateRequest, Generator};
use seampact_target_testing::{TestResult, file_text, reference_ir};

const PLACEMENT_PATH: &str = "fastapi.py";
const PARAMETER: &str = "input_rules: _runtime.InputRules | None = None,";
const ARGUMENT: &str = "input_rules=input_rules or {},";

fn placement(input_rules: Option<bool>) -> TestResult<String> {
    let ir = reference_ir("tasks")?;
    let defaults = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let options =
        input_rules.map(|flag| JsonValue::object([("inputRules", JsonValue::Bool(flag))]));
    let generated = Generator::generate(
        &FASTAPI,
        &GenerateRequest::new(&ir)
            .with_artefacts(&defaults)
            .with_options(options.as_ref()),
    )?;

    file_text(&generated, PLACEMENT_PATH)
}

#[test]
fn input_rules_on_adds_the_keyword_and_passes_it_to_the_binding() -> TestResult {
    let on = placement(Some(true))?;

    assert!(on.contains(PARAMETER), "{on}");
    assert!(on.contains(ARGUMENT), "{on}");

    Ok(())
}

#[test]
fn input_rules_off_or_absent_leaves_the_placement_unchanged() -> TestResult {
    let absent = placement(None)?;

    assert!(!absent.contains("input_rules"), "{absent}");
    assert_eq!(placement(Some(false))?, absent);

    Ok(())
}
