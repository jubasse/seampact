//! The optional resource class of a collection whose records `@seampact/pack-jsonapi` renders:
//! written for the pack's format only, and accepted where the record is.

use seampact_gen_laravel::LARAVEL;
use seampact_ir::ContractIr;
use seampact_target::{ArtefactSet, GenerateRequest, Generator, TargetFailure};
use seampact_target_testing::{TestResult, file_text};
use serde_json::{Value, json};

const NOTES_IR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/pack-jsonapi/expected/ir/notes.ir.json"
);
const RESOURCE_FILE: &str = "NotesJsonApiResource.php";
const TAGS_RESOURCE_FILE: &str = "TagsJsonApiResource.php";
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
        "@template TResource of object",
        "@property TResource $resource",
        "@return array<array-key, mixed>",
        "/** @var array{id: string, attributes?: object} $resolved */",
        "/** @var list<string> */\n    public $attributes = ['title'];",
        "/** @var array<string, class-string<JsonApiResource>> */\n    public $relationships = [",
        "protected bool $usesRequestQueryString = false;",
        "return 'notes';",
        "/** @var object{noteId: string} $held */\n        $held = $this->resource;",
        "return $held->noteId;",
        "'noteId' => $resolved['id']",
    ] {
        assert!(resource.contains(expected), "{expected}\n{resource}");
    }

    Ok(())
}

#[test]
fn the_relationship_fields_leave_the_attributes_and_the_resource_maps_each_relationship_to_its_target()
-> TestResult {
    let files = notes_files_after(|_| ())?;
    let notes = text_of(&files, RESOURCE_FILE).ok_or("no NotesJsonApiResource.php")?;
    let tags = text_of(&files, TAGS_RESOURCE_FILE).ok_or("no TagsJsonApiResource.php")?;

    for expected in [
        "'mainTag' => TagsJsonApiResource::class",
        "'tags' => TagsJsonApiResource::class",
        "...$this->seampactRelated('mainTag', 'mainTag', false)",
        "...$this->seampactRelated('tags', 'tags', true)",
        "protected function seampactRelated(string $name, string $field, bool $many): array",
        "if (!$many || $related === null) {\n            return [$field => $related];\n        }",
        "/** @var iterable<object> $related */\n        return [$field => iterator_to_array($related, false)];",
        "its attributes, type and id, and its relationships.",
    ] {
        assert!(notes.contains(expected), "{expected}\n{notes}");
    }

    assert!(notes.contains("public $attributes = ['title'];"), "{notes}");
    assert!(tags.contains("public $relationships = [];"), "{tags}");
    assert!(!tags.contains("seampactRelated"), "{tags}");

    Ok(())
}

#[test]
fn a_relationship_target_with_no_operation_still_gets_its_resource_class() -> TestResult {
    let files = notes_files_after(|document| {
        if let Some(operations) = document["operations"].as_array_mut() {
            operations.retain(|operation| operation["id"] != "getTag");
        }
    })?;
    let notes = text_of(&files, RESOURCE_FILE).ok_or("no NotesJsonApiResource.php")?;
    let tags = text_of(&files, TAGS_RESOURCE_FILE).ok_or("no TagsJsonApiResource.php")?;

    assert!(
        notes.contains("'tags' => TagsJsonApiResource::class"),
        "{notes}"
    );
    assert!(tags.contains("public $attributes = ['label'];"), "{tags}");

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
        response.contains("@param  Note|NotesJsonApiResource<*>  $body"),
        "{response}"
    );
    assert!(
        page.contains("list<Note|NotesJsonApiResource<*>>  $items"),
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

#[test]
fn an_include_role_that_repeats_its_key_is_refused_by_name() -> TestResult {
    let refusal = notes_files_after(|document| {
        document["formats"]["jsonapi"]["request"]["include"]["style"] = Value::from("repeat");
    })
    .err()
    .ok_or("a repeat include style was generated")?;
    let Some(TargetFailure::Refused(refused)) = refusal.downcast_ref::<TargetFailure>() else {
        return Err(format!("not a refusal: {refusal}").into());
    };

    assert!(
        refused
            .0
            .iter()
            .any(|refusal| refusal.message.contains("include style 'repeat'")),
        "{refused:?}"
    );

    Ok(())
}

#[test]
fn an_integer_id_is_written_as_a_string_and_a_null_is_left_to_laravel() -> TestResult {
    let files = notes_files_after(|document| {
        if let Some(properties) = document
            .pointer_mut("/schemas/Note/properties")
            .and_then(Value::as_array_mut)
        {
            for property in properties {
                if property.get("name") == Some(&Value::from("noteId"))
                    && let Some(written) = property.pointer_mut("/type")
                {
                    *written = json!({"kind": "scalar", "type": "integer", "refinements": {}});
                }
            }
        }
    })?;
    let resource = text_of(&files, RESOURCE_FILE).ok_or("no NotesJsonApiResource.php")?;

    for expected in [
        "/** @var object{noteId: int|null} $held */",
        "return $held->noteId === null ? null : strval($held->noteId);",
    ] {
        assert!(resource.contains(expected), "{expected}\n{resource}");
    }

    Ok(())
}
