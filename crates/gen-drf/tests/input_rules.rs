//! What the entry's `inputRules` option changes in the settings module of the `drf` target: the
//! `input_rules` key of `settings.SEAMPACT["<api>"]`, and nothing when off.

use seampact_gen_drf::DRF;
use seampact_json::JsonValue;
use seampact_target::{ArtefactSet, GenerateRequest, Generator};
use seampact_target_testing::{TestResult, file_text, reference_ir};

const SETTINGS_PATH: &str = "settings.py";
const KEY_ANNOTATION: &str = "input_rules: _abc.Mapping[str, _abc.Mapping[str, str]]";
const KEY_NAME: &str = "\"input_rules\"";

fn settings(input_rules: Option<bool>) -> TestResult<String> {
    let ir = reference_ir("tasks")?;
    let defaults = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let options =
        input_rules.map(|flag| JsonValue::object([("inputRules", JsonValue::Bool(flag))]));
    let generated = Generator::generate(
        &DRF,
        &GenerateRequest::new(&ir)
            .with_artefacts(&defaults)
            .with_options(options.as_ref()),
    )?;

    file_text(&generated, SETTINGS_PATH)
}

#[test]
fn input_rules_on_adds_the_settings_key_and_lists_it_as_accepted() -> TestResult {
    let on = settings(Some(true))?;

    assert!(on.contains(KEY_ANNOTATION), "{on}");
    assert!(on.contains(KEY_NAME), "{on}");

    Ok(())
}

#[test]
fn input_rules_off_or_absent_leaves_the_settings_unchanged() -> TestResult {
    let absent = settings(None)?;

    assert!(!absent.contains("input_rules"), "{absent}");
    assert_eq!(settings(Some(false))?, absent);

    Ok(())
}
