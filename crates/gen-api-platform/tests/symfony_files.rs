//! Every file the `api-platform` target writes beside its own is the Symfony target's, byte for
//! byte, so what the Symfony runtime checks prove of those files holds here too.

mod support;

use std::collections::BTreeMap;

use seampact_gen_api_platform::API_PLATFORM;
use seampact_gen_symfony::SYMFONY;
use seampact_target::Generator;
use seampact_target_testing::TestResult;

use support::generate_tasks;

const INPUT_RULES_FILE_SUFFIX: &str = "InputRules.php";
/// The line of the Symfony bundle that hands the input rules to the boot check.
const INPUT_RULES_ARGUMENT: &str = "'inputRules' => ";

fn files_of(generator: &dyn Generator) -> TestResult<BTreeMap<String, String>> {
    let generated = generate_tasks(generator, None)?
        .map_err(|codes| format!("the reference contract was refused: {codes:?}"))?;

    Ok(generated
        .files
        .into_iter()
        .map(|file| (file.path.to_string(), file.contents))
        .collect())
}

fn is_api_platform_file(path: &str) -> bool {
    path.split('/').any(|segment| segment == "ApiPlatform")
        || path.ends_with("Boundary.php")
        || path.ends_with("SeampactBundle.php")
}

// API Platform refuses the input rules by default, so Symfony's are not part of the comparison.
fn without_input_rules(files: BTreeMap<String, String>) -> BTreeMap<String, String> {
    files
        .into_iter()
        .filter(|(path, _)| !path.ends_with(INPUT_RULES_FILE_SUFFIX))
        .map(|(path, contents)| {
            let contents = contents
                .split_inclusive('\n')
                .filter(|line| !line.trim_start().starts_with(INPUT_RULES_ARGUMENT))
                .collect();

            (path, contents)
        })
        .collect()
}

#[test]
fn every_other_file_is_the_symfony_target_s() -> TestResult {
    let mut api_platform = files_of(&API_PLATFORM)?;
    let mut symfony = without_input_rules(files_of(&SYMFONY)?);

    api_platform.retain(|path, _| !is_api_platform_file(path));
    symfony.retain(|path, _| !is_api_platform_file(path));

    assert!(!symfony.is_empty(), "no shared file was compared");
    assert_eq!(
        api_platform.keys().collect::<Vec<_>>(),
        symfony.keys().collect::<Vec<_>>()
    );

    for (path, contents) in &symfony {
        assert_eq!(api_platform.get(path), Some(contents), "{path}");
    }

    Ok(())
}
