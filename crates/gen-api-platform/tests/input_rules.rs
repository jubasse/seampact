//! What the entry's `inputRules` option changes on the `api-platform` target: the input rules
//! interface of the Symfony placement and the metadata check's `$inputRules` argument, and nothing
//! when off.

use seampact_gen_api_platform::API_PLATFORM;
use seampact_json::JsonValue;
use seampact_target::{ArtefactSet, GenerateRequest, Generated, Generator};
use seampact_target_testing::{TestResult, reference_ir, refusals_of};

const INTERFACE_FILE_SUFFIX: &str = "Symfony/TasksInputRules.php";
const BUNDLE_FILE_SUFFIX: &str = "Symfony/TasksSeampactBundle.php";
const TAGGED_ARGUMENT: &str = "'$inputRules'";

fn generate(option: Option<JsonValue>) -> TestResult<Result<Generated, Vec<String>>> {
    let ir = reference_ir("tasks")?;
    let defaults = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let options = option.map(|value| JsonValue::object([("inputRules", value)]));
    let outcome = Generator::generate(
        &API_PLATFORM,
        &GenerateRequest::new(&ir)
            .with_artefacts(&defaults)
            .with_options(options.as_ref())
            .with_output_namespace(Some("App\\Tasks")),
    );

    match outcome {
        Ok(generated) => Ok(Ok(generated)),
        Err(failure) => Ok(Err(refusals_of(failure)?
            .into_iter()
            .map(|refusal| refusal.code)
            .collect())),
    }
}

fn contents_ending(generated: &Generated, suffix: &str) -> Option<String> {
    generated
        .files
        .iter()
        .find(|file| file.path.ends_with(suffix))
        .map(|file| file.contents.clone())
}

#[test]
fn input_rules_on_writes_the_interface_and_the_metadata_check_takes_no_tagged_argument()
-> TestResult {
    let Ok(on) = generate(Some(JsonValue::Bool(true)))? else {
        return Err("the option on was refused".into());
    };
    let bundle = contents_ending(&on, BUNDLE_FILE_SUFFIX).ok_or("no bundle file")?;

    assert!(contents_ending(&on, INTERFACE_FILE_SUFFIX).is_some());
    assert!(bundle.contains("metadata_check"), "{bundle}");
    assert!(!bundle.contains(TAGGED_ARGUMENT), "{bundle}");

    Ok(())
}

#[test]
fn input_rules_off_or_absent_writes_no_interface_and_keeps_the_tagged_refusal() -> TestResult {
    let Ok(absent) = generate(None)? else {
        return Err("the option absent was refused".into());
    };
    let Ok(off) = generate(Some(JsonValue::Bool(false)))? else {
        return Err("the option off was refused".into());
    };
    let bundle = contents_ending(&absent, BUNDLE_FILE_SUFFIX).ok_or("no bundle file")?;

    assert!(contents_ending(&absent, INTERFACE_FILE_SUFFIX).is_none());
    assert!(bundle.contains(TAGGED_ARGUMENT), "{bundle}");
    assert_eq!(absent, off);

    Ok(())
}

#[test]
fn a_value_that_is_not_a_boolean_is_refused_by_name() -> TestResult {
    let Err(codes) = generate(Some(JsonValue::text("yes")))? else {
        return Err("a text value was accepted".into());
    };

    assert_eq!(codes, vec!["options.inputRules.invalid".to_owned()]);

    Ok(())
}
