//! The optional resource class of a collection whose records `@seampact/pack-jsonapi` renders:
//! written for the pack's format only, and accepted where the record is.

use seampact_gen_laravel::LARAVEL;
use seampact_ir::ContractIr;
use seampact_target::{ArtefactSet, GenerateRequest, Generator};
use seampact_target_testing::{TestResult, file_text};
use serde_json::Value;

const NOTES_IR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/pack-jsonapi/expected/ir/notes.ir.json"
);
const RESOURCE_FILE: &str = "NotesJsonApiResource.php";
const RECORD_RESPONSE_FILE: &str = "GetNoteResponse200.php";

fn notes_files_after(edit: impl FnOnce(&mut Value)) -> TestResult<Vec<(String, String)>> {
    let mut document: Value = serde_json::from_str(&std::fs::read_to_string(NOTES_IR)?)?;

    edit(&mut document);

    let ir = ContractIr::from_json_text(&document.to_string())?;
    let everything = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let generated = Generator::generate(
        &LARAVEL,
        &GenerateRequest::new(&ir)
            .with_artefacts(&everything)
            .with_output_namespace(Some("App\\Notes")),
    )?;

    generated
        .files
        .iter()
        .map(|file| Ok((file.path.clone(), file_text(&generated, &file.path)?)))
        .collect()
}

fn text_of<'files>(files: &'files [(String, String)], name: &str) -> Option<&'files str> {
    files
        .iter()
        .find(|(path, _)| path.ends_with(name))
        .map(|(_, text)| text.as_str())
}

#[test]
fn a_collection_rendered_by_the_jsonapi_pack_gets_an_abstract_resource_of_its_attributes()
-> TestResult {
    let files = notes_files_after(|_| ())?;
    let resource = text_of(&files, RESOURCE_FILE).ok_or("no NotesJsonApiResource.php")?;

    for expected in [
        "abstract class NotesJsonApiResource extends JsonApiResource",
        "@template TResource",
        "public $attributes = ['title'];",
        "public $relationships = [];",
        "protected bool $usesRequestQueryString = false;",
        "return 'notes';",
        "return $this->resource->noteId;",
        "'noteId' => $resolved['id']",
    ] {
        assert!(resource.contains(expected), "{expected}\n{resource}");
    }

    Ok(())
}

#[test]
fn the_record_response_and_the_page_items_accept_the_resource_beside_the_record() -> TestResult {
    let files = notes_files_after(|_| ())?;
    let response = text_of(&files, RECORD_RESPONSE_FILE).ok_or("no GetNoteResponse200.php")?;
    let page = text_of(&files, "ListNotesPage.php").ok_or("no ListNotesPage.php")?;

    assert!(
        response.contains("public Note|NotesJsonApiResource $body"),
        "{response}"
    );
    assert!(
        page.contains("list<Note|NotesJsonApiResource>  $items"),
        "{page}"
    );

    Ok(())
}

#[test]
fn a_format_the_api_declares_itself_writes_no_resource_and_keeps_the_record_type() -> TestResult {
    let files = notes_files_after(|document| {
        document["formats"]["jsonapi"]["origin"]["layer"] = Value::from("api");
    })?;
    let response = text_of(&files, RECORD_RESPONSE_FILE).ok_or("no GetNoteResponse200.php")?;

    assert!(text_of(&files, RESOURCE_FILE).is_none(), "{files:?}");
    assert!(response.contains("public Note $body"), "{response}");

    Ok(())
}
