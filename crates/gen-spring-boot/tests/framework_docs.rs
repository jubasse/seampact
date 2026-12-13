//! `frameworkDocs: off` writes the properties file that turns springdoc's document off and says
//! so in the contract table; `keep` writes neither.

use seampact_gen_spring_boot::SPRING_BOOT;
use seampact_json::JsonValue;
use seampact_target::{ArtefactSet, FrameworkDocs, GenerateRequest, Generated, Generator};
use seampact_target_testing::{TestResult, file_text, reference_ir};

const PROPERTIES_PATH: &str = "seampact-tasks.properties";
// The table is a JSON text inside a Java string, so its quotes are escaped.
const TABLE_DOCS_OFF: &str = r#"\"frameworkDocs\":\"off\""#;
const TABLE_DOCS_KEEP: &str = r#"\"frameworkDocs\":\"keep\""#;

fn generated(framework_docs: FrameworkDocs) -> TestResult<Generated> {
    let ir = reference_ir("tasks")?;
    let options = JsonValue::object([("package", JsonValue::text("com.example.api"))]);
    let defaults = ArtefactSet::new(["bootCheck".to_owned(), "accessHooks".to_owned()]);
    let request = GenerateRequest::new(&ir)
        .with_options(Some(&options))
        .with_artefacts(&defaults)
        .with_framework_docs(Some(framework_docs));

    Ok(Generator::generate(&SPRING_BOOT, &request)?)
}

fn contract_table(generated: &Generated) -> TestResult<String> {
    let path = generated
        .files
        .iter()
        .map(|file| file.path.as_str())
        .find(|path| path.ends_with("TasksContractTable.java"))
        .ok_or("the target wrote no TasksContractTable.java")?;

    file_text(generated, path)
}

#[test]
fn off_writes_the_properties_file_and_the_table_says_off() -> TestResult {
    let generated = generated(FrameworkDocs::Off)?;

    assert_eq!(
        file_text(&generated, PROPERTIES_PATH)?,
        "springdoc.api-docs.enabled=false\n"
    );
    assert!(contract_table(&generated)?.contains(TABLE_DOCS_OFF));

    Ok(())
}

#[test]
fn keep_writes_no_properties_file_and_the_table_says_keep() -> TestResult {
    let generated = generated(FrameworkDocs::Keep)?;

    assert!(
        generated
            .files
            .iter()
            .all(|file| file.path != PROPERTIES_PATH),
        "{:?}",
        generated
            .files
            .iter()
            .map(|file| &file.path)
            .collect::<Vec<_>>()
    );
    assert!(contract_table(&generated)?.contains(TABLE_DOCS_KEEP));

    Ok(())
}
