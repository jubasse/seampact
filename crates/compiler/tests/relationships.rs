//! Relationships and the include role: each refusal of the grammar and the include derivation, over a small
//! workspace compiled from memory.

use std::error::Error;

use camino::Utf8PathBuf;
use indexmap::IndexMap;
use seampact_compiler::{PipelineOptions, PipelineResult, compile_workspace};
use seampact_ir::{Operation, QueryStyle};
use seampact_load::{LoadOptions, MemoryReader};

const WORKSPACE: &str = "workspace:\n  apis:\n    notes: ./notes.api.yaml\n";

const FORMATS: &str = "
formats:
  jsonapi:
    media: application/vnd.api+json
    request:
      include: { query: include }
    identifier: { type: $collection, id: '${id}' }
    relationship: { data: $linkage }
    success:
      item:
        body:
          data: { type: $collection, id: '${id}', attributes: $fields, relationships: $relationships }
          included: { $each: $included, $as: { type: $itemCollection, id: '${itemId}', attributes: $itemFields } }
    error:
      body: { errors: [{ status: '${status}', code: $code, title: $title }] }
pagings:
  jsonapiPages:
    request:
      page: { query: 'page[number]' }
      limit: { query: 'page[size]' }
    response:
      body:
        data: { $each: $items, $as: { type: $collection, id: '${itemId}', attributes: $itemFields, relationships: $itemRelationships } }
        included: { $each: $included, $as: { type: $itemCollection, id: '${itemId}', attributes: $itemFields } }
        meta: { total: $total }
conventions:
  format: jsonapi
  paging: { default: jsonapiPages }
";

const SCHEMAS: &str = "
schemas:
  NoteId: { type: string, format: uuid }
  TagId: { type: string, format: uuid }
  UserId: { type: string, format: uuid }
  Tag:
    type: object
    required: [tagId, label]
    properties:
      tagId: TagId
      label: { type: string }
  User:
    type: object
    required: [userId, name]
    properties:
      userId: UserId
      name: { type: string }
  Note:
    type: object
    required: [noteId, title]
    properties:
      noteId: NoteId
      title: { type: string }
      tags: { type: array, items: Tag }
      author: { $ref: User, nullable: true }
";

const RELATIONSHIPS: &str = "
        relationships:
          tags: { collection: tags, many: true }
          author: { collection: users }
";

fn api(relationships: &str, formats: &str) -> String {
    format!(
        "api:\n  name: notes\n  version: 1\n  kind: product\n  maturity: provisional\n{formats}{SCHEMAS}
surfaces:
  app:
    prefix: /v{{version}}
    access: {{ public: \"Anyone may call this api.\" }}
    routes:
      notes:
        kind: collection
        id: {{ noteId: NoteId }}
        item: Note
        ops:
          list: {{ paging: {{ jsonapiPages: {{ maxLimit: 50 }} }} }}
          get: {{}}{relationships}
      tags:
        kind: collection
        id: {{ tagId: TagId }}
        item: Tag
        ops: [get]
      users:
        kind: collection
        id: {{ userId: UserId }}
        item: User
        ops: [get]
"
    )
}

fn compile(source: String) -> Result<PipelineResult, Box<dyn Error>> {
    compile_files(vec![
        ("workspace.yaml".to_owned(), WORKSPACE.to_owned()),
        ("notes.api.yaml".to_owned(), source),
    ])
}

fn compile_files(files: Vec<(String, String)>) -> Result<PipelineResult, Box<dyn Error>> {
    let reader = MemoryReader::new(files);
    let options = PipelineOptions {
        load: LoadOptions {
            reader: &reader,
            entry: "workspace.yaml",
        },
        imports: &IndexMap::default(),
    };

    Ok(compile_workspace(&options)?)
}

// The rule and the message of every diagnostic of the api.
fn reported(result: &PipelineResult) -> Vec<(String, String)> {
    result
        .apis
        .iter()
        .flat_map(|api| api.diagnostics.iter())
        .map(|diagnostic| (diagnostic.rule.to_string(), diagnostic.message.clone()))
        .collect()
}

fn operations(result: &PipelineResult) -> Result<&[Operation], Box<dyn Error>> {
    let ir = result
        .apis
        .first()
        .and_then(|api| api.ir.as_ref())
        .ok_or("the api compiled to no IR")?;

    Ok(&ir.operations)
}

fn operation<'ir>(
    operations: &'ir [Operation],
    id: &str,
) -> Result<&'ir Operation, Box<dyn Error>> {
    operations
        .iter()
        .find(|candidate| candidate.id.as_str() == id)
        .ok_or_else(|| format!("no operation {id}").into())
}

#[test]
fn an_item_and_a_page_derive_the_include_parameter_from_the_relationships()
-> Result<(), Box<dyn Error>> {
    let result = compile(api(RELATIONSHIPS, FORMATS))?;

    assert_eq!(reported(&result), [], "a valid contract compiles clean");

    let operations = operations(&result)?;

    for id in ["getNote", "listNotes"] {
        let note = operation(operations, id)?;
        let include = note.include.as_ref().ok_or("no include member")?;
        let param = note
            .params
            .query
            .iter()
            .find(|param| param.name == "include")
            .ok_or("no include parameter")?;

        assert_eq!(include.param, "include", "operation {id}");
        assert!(!param.required, "operation {id}");
        assert_eq!(
            param
                .derived_from
                .as_ref()
                .map(|derived| derived.derivation.as_str()),
            Some("format.include"),
            "operation {id}"
        );
        assert!(
            note.features
                .iter()
                .any(|feature| feature.as_str() == "relationships"),
            "operation {id} lists the relationships feature"
        );
    }

    let tag = operation(operations, "getTag")?;

    assert!(
        tag.include.is_none(),
        "a resource without relationships derives none"
    );
    assert!(
        tag.features
            .iter()
            .any(|feature| feature.as_str() == "relationships"),
        "a format with the include role makes every operation refuse the key"
    );

    Ok(())
}

#[test]
fn a_relationship_to_an_unknown_collection_is_refused_by_name() -> Result<(), Box<dyn Error>> {
    let relationships =
        "\n        relationships:\n          tags: { collection: labels, many: true }\n";
    let result = compile(api(relationships, FORMATS))?;
    let rules: Vec<String> = reported(&result)
        .into_iter()
        .map(|(rule, _)| rule)
        .collect();

    assert_eq!(rules, ["seampact/tree/relationship-target"]);

    Ok(())
}

#[test]
fn a_relationship_whose_field_is_missing_from_the_item_is_refused_by_name()
-> Result<(), Box<dyn Error>> {
    let relationships =
        "\n        relationships:\n          likes: { collection: tags, many: true }\n";
    let result = compile(api(relationships, FORMATS))?;

    assert_eq!(
        reported(&result)
            .iter()
            .map(|(rule, _)| rule.as_str())
            .collect::<Vec<_>>(),
        ["seampact/tree/relationship-field"]
    );

    Ok(())
}

#[test]
fn a_relationship_field_that_is_required_is_refused_by_name() -> Result<(), Box<dyn Error>> {
    let source = api(RELATIONSHIPS, FORMATS).replace(
        "required: [noteId, title]",
        "required: [noteId, title, tags]",
    );
    let result = compile(source)?;
    let found = reported(&result);

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "seampact/tree/relationship-field");
    assert!(found[0].1.contains("is not optional"), "{found:?}");

    Ok(())
}

#[test]
fn a_format_that_writes_relationship_slots_without_the_keys_that_render_them_is_refused_by_name()
-> Result<(), Box<dyn Error>> {
    let formats = FORMATS.replace("    identifier: { type: $collection, id: '${id}' }\n", "");
    let result = compile(api(RELATIONSHIPS, &formats))?;
    let found = reported(&result);

    assert!(!found.is_empty(), "the missing identifier is reported");
    assert!(
        found.iter().all(
            |(rule, message)| rule == "seampact/tree/format-relationships"
                && message.contains("identifier")
        ),
        "{found:?}"
    );

    Ok(())
}

#[test]
fn a_paging_style_that_writes_relationship_slots_needs_the_keys_of_the_operation_format()
-> Result<(), Box<dyn Error>> {
    let formats = FORMATS
        .replace("    identifier: { type: $collection, id: '${id}' }\n", "")
        .replace(", relationships: $relationships", "")
        .replace(
            "          included: { $each: $included, $as: { type: $itemCollection, id: '${itemId}', attributes: $itemFields } }\n",
            "",
        );
    let result = compile(api(RELATIONSHIPS, &formats))?;
    let found = reported(&result);

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "seampact/tree/format-relationships");
    assert!(
        found[0].1.contains("listNotes")
            && found[0].1.contains("jsonapiPages")
            && found[0].1.contains("identifier"),
        "the message names the operation, the style and the missing key: {found:?}"
    );

    Ok(())
}

#[test]
fn the_repeat_style_of_the_include_role_derives_an_exploded_list() -> Result<(), Box<dyn Error>> {
    let formats = FORMATS.replace(
        "include: { query: include }",
        "include: { query: include, style: repeat }",
    );
    let result = compile(api(RELATIONSHIPS, &formats))?;

    assert_eq!(reported(&result), []);

    let operations = operations(&result)?;
    let note = operation(operations, "getNote")?;
    let wire = note
        .params
        .query
        .iter()
        .find(|param| param.name == "include")
        .and_then(|param| param.wire.as_ref())
        .ok_or("no wire on the include parameter")?;

    assert!(wire.explode, "repeat sends the key once per name");
    assert_eq!(wire.style, QueryStyle::Form);

    Ok(())
}

fn reference_file(path: &str) -> Result<String, Box<dyn Error>> {
    let file = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/reference")
        .join(path);

    Ok(std::fs::read_to_string(file)?)
}

fn service_api(routes: &str) -> String {
    format!(
        "api:\n  name: notesService\n  version: 1\n  kind: service\n  caller: {{ identity: service, right: callerService }}\n  maturity: provisional\n\
         surfaces:\n  internal:\n    prefix: /internal/v{{version}}\n    requires: [{{ right: callerService, params: {{ allowed: [catalog] }} }}]\n    routes:\n{routes}"
    )
}

// The notes api and a service api relaying `routes`; the shared files of the reference workspace give the service
// identity, so the notes api names its user id differently.
fn compile_with_service(routes: &str) -> Result<PipelineResult, Box<dyn Error>> {
    let notes = api(RELATIONSHIPS, FORMATS).replace("UserId", "AuthorId");
    let workspace = "workspace:\n  apis:\n    notes: ./notes.api.yaml\n    notesService: ./service.api.yaml\n  shared: ./shared/base.yaml\n";

    compile_files(vec![
        ("workspace.yaml".to_owned(), workspace.to_owned()),
        (
            "shared/base.yaml".to_owned(),
            reference_file("shared/base.yaml")?,
        ),
        (
            "shared/schemas.yaml".to_owned(),
            reference_file("shared/schemas.yaml")?,
        ),
        ("notes.api.yaml".to_owned(), notes),
        ("service.api.yaml".to_owned(), service_api(routes)),
    ])
}

fn service_operations(result: &PipelineResult) -> Result<&[Operation], Box<dyn Error>> {
    let ir = result
        .apis
        .iter()
        .find(|api| api.api == "notesService")
        .and_then(|api| api.ir.as_ref())
        .ok_or("the service api compiled to no IR")?;

    Ok(&ir.operations)
}

fn member_paths(operation: &Operation) -> Vec<(String, Option<String>)> {
    operation
        .resource
        .iter()
        .flat_map(|resource| resource.relationships.iter().flatten())
        .map(|relationship| {
            (
                relationship.name.clone(),
                relationship.target.member_path.clone(),
            )
        })
        .collect()
}

#[test]
fn a_relay_route_copies_the_relationships_and_rewrites_the_member_paths_of_the_relayed_targets()
-> Result<(), Box<dyn Error>> {
    let result = compile_with_service(
        "      getNote: { relays: notes.getNote }\n      getTag: { relays: notes.getTag }\n",
    )?;
    let found: Vec<_> = reported(&result);

    assert_eq!(found, [], "the relay workspace compiles clean");

    let note = operation(service_operations(&result)?, "getNote")?;
    let tag_path = operation(service_operations(&result)?, "getTag")?
        .path
        .clone();

    assert_eq!(
        member_paths(note),
        [
            ("author".to_owned(), None),
            ("tags".to_owned(), Some(tag_path)),
        ],
        "the relayed tags member get is rewritten to the relay path, the not relayed author one is dropped"
    );
    assert!(
        note.include.is_some(),
        "the relay route carries the include parameter"
    );

    Ok(())
}

#[test]
fn a_relay_route_drops_the_member_path_of_a_target_it_does_not_relay() -> Result<(), Box<dyn Error>>
{
    let result = compile_with_service("      getNote: { relays: notes.getNote }\n")?;

    assert_eq!(reported(&result), []);

    let note = operation(service_operations(&result)?, "getNote")?;

    assert_eq!(
        member_paths(note),
        [("author".to_owned(), None), ("tags".to_owned(), None)],
        "no relayed member get: no member path"
    );

    Ok(())
}
