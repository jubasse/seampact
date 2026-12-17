//! The input rules the `symfony` target always writes: the interface beside the bundle, and a
//! boot check that takes no `$inputRules` argument.

use seampact_gen_symfony::SYMFONY;
use seampact_target::{ArtefactSet, GenerateRequest, Generated, Generator};
use seampact_target_testing::{TestResult, reference_ir};

const INTERFACE_FILE_SUFFIX: &str = "Symfony/TasksInputRules.php";
const BUNDLE_FILE_SUFFIX: &str = "Symfony/TasksSeampactBundle.php";
const TAGGED_ARGUMENT: &str = "'$inputRules'";

fn generate_tasks() -> TestResult<Generated> {
    let ir = reference_ir("tasks")?;
    let defaults = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let request = GenerateRequest::new(&ir)
        .with_artefacts(&defaults)
        .with_output_namespace(Some("App\\Tasks"));

    Generator::generate(&SYMFONY, &request).map_err(|_| "the tasks api was refused".into())
}

fn contents_ending(generated: &Generated, suffix: &str) -> Option<String> {
    generated
        .files
        .iter()
        .find(|file| file.path.ends_with(suffix))
        .map(|file| file.contents.clone())
}

#[test]
fn the_input_rules_interface_is_written_and_the_boot_check_takes_no_tagged_argument() -> TestResult
{
    let generated = generate_tasks()?;
    let bundle = contents_ending(&generated, BUNDLE_FILE_SUFFIX).ok_or("no bundle file")?;

    assert!(contents_ending(&generated, INTERFACE_FILE_SUFFIX).is_some());
    assert!(bundle.contains("BootCheckPass"), "{bundle}");
    assert!(!bundle.contains(TAGGED_ARGUMENT), "{bundle}");

    Ok(())
}
