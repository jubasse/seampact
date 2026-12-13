//! A request field whose wire name holds a dot is one key of the Laravel validation data, never a
//! nested path: the generated rule keys and the `failed()` name map write the dot escaped.

use seampact_gen_laravel::LARAVEL;
use seampact_ir::ContractIr;
use seampact_target::{ArtefactSet, GenerateRequest, Generator};
use seampact_target_testing::{TestResult, file_text};

const PACK_IR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/golden/pack-laravel/tasks.ir.json"
);
const TITLE_MEMBER: &str = "\"name\": \"title\"";
const DOTTED_MEMBER: &str = "\"name\": \"task.title\"";

fn create_task_request_with_dotted_title() -> TestResult<String> {
    let document = std::fs::read_to_string(PACK_IR)?.replace(TITLE_MEMBER, DOTTED_MEMBER);
    let ir = ContractIr::from_json_text(&document)?;
    let everything = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let generated = Generator::generate(
        &LARAVEL,
        &GenerateRequest::new(&ir)
            .with_artefacts(&everything)
            .with_output_namespace(Some("App\\Tasks")),
    )?;
    let path = generated
        .files
        .iter()
        .map(|file| file.path.as_str())
        .find(|path| path.ends_with("CreateTaskRequest.php"))
        .ok_or("the target wrote no CreateTaskRequest.php")?;

    file_text(&generated, path)
}

#[test]
fn a_dotted_wire_name_is_written_escaped_in_every_rule_key() -> TestResult {
    let request = create_task_request_with_dotted_title()?;

    assert!(request.contains("'body.task~1title'"), "{request}");
    assert!(!request.contains("body.task.title"), "{request}");

    Ok(())
}
