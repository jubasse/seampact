//! A map of a request body is checked value by value: the generated rule keys name each value as
//! `<map>.*`, at every depth, and a map that holds itself is refused instead of walked for ever.

use seampact_gen_laravel::LARAVEL;
use seampact_ir::ContractIr;
use seampact_target::{ArtefactSet, GenerateRequest, Generator};
use seampact_target_testing::{TestResult, file_text};
use serde_json::{Value, json};

const PACK_IR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/golden/pack-laravel/tasks.ir.json"
);

fn string_type() -> Value {
    json!({ "kind": "scalar", "type": "string", "refinements": { "minLength": 2 } })
}

fn reference(schema: &str) -> Value {
    json!({ "kind": "ref", "schema": schema })
}

// `json!` takes its values by reference.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the calls read better without &"
)]
fn property(name: &str, r#type: Value) -> Value {
    json!({
        "name": name, "type": r#type, "deprecated": false, "docs": {}, "extensions": {},
        "nullable": false, "optional": true, "sensitive": false,
        "origin": { "layer": "api", "pointer": "/schemas/CreateTask" },
    })
}

fn schema(id: &str, kind: &str, (member, held): (&str, Value)) -> Value {
    let mut schema = json!({
        "id": id, "kind": kind, "directions": ["input"], "docs": {}, "examples": [],
        "extensions": {}, "name": { "role": "schema", "segments": [id.to_lowercase()] },
        "origin": { "layer": "api", "pointer": "/schemas/CreateTask" },
    });

    if let Some(members) = schema.as_object_mut() {
        members.insert(member.to_owned(), held);
    }

    schema
}

// The create task body with the given members added, and the schemas they name.
fn create_task_request(members: Vec<Value>, schemas: Vec<Value>) -> TestResult<String> {
    create_task_request_of(&create_task_document(members, schemas)?)
}

fn create_task_document(members: Vec<Value>, schemas: Vec<Value>) -> TestResult<Value> {
    let mut document: Value = serde_json::from_str(&std::fs::read_to_string(PACK_IR)?)?;

    document
        .pointer_mut("/schemas/CreateTask/properties")
        .and_then(Value::as_array_mut)
        .ok_or("the fixture has no CreateTask properties")?
        .extend(members);

    let declared = document
        .get_mut("schemas")
        .and_then(Value::as_object_mut)
        .ok_or("the fixture has no schemas")?;

    for added in schemas {
        let id = added
            .get("id")
            .and_then(Value::as_str)
            .ok_or("a schema without id")?
            .to_owned();
        declared.insert(id, added);
    }

    Ok(document)
}

fn create_task_request_of(document: &Value) -> TestResult<String> {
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

// The text of one entry of `contractRules()`, from its key to the end of its rules.
fn rules_of<'text>(request: &'text str, key: &str) -> TestResult<&'text str> {
    let (_, entry) = request
        .split_once(&format!("'{key}' => [\n"))
        .ok_or_else(|| format!("no rule for '{key}' in:\n{request}"))?;
    let (rules, _) = entry
        .split_once("\n            ],")
        .ok_or("the rules of a key do not end")?;

    Ok(rules)
}

#[test]
fn the_values_of_a_map_are_checked_under_any_key_at_every_depth() -> TestResult {
    let request = create_task_request(
        vec![
            property("x/y", reference("Labels")),
            property("a~b", reference("Grid")),
            property("lists", reference("Lists")),
        ],
        vec![
            schema("Labels", "map", ("values", string_type())),
            schema(
                "Part",
                "object",
                ("properties", json!([property("x/y", string_type())])),
            ),
            schema("Parts", "map", ("values", reference("Part"))),
            schema("Grid", "map", ("values", reference("Parts"))),
            schema(
                "Lists",
                "map",
                (
                    "values",
                    json!({ "kind": "array", "items": string_type(), "maxItems": 3 }),
                ),
            ),
        ],
    )?;

    assert!(rules_of(&request, "body.x/y")?.contains("TypeRule::OBJECT"));
    assert!(rules_of(&request, "body.x/y.*")?.contains("TypeRule::STRING"));
    assert!(rules_of(&request, "body.x/y.*")?.contains("min:2"));
    assert!(rules_of(&request, "body.a~0b.*")?.contains("TypeRule::OBJECT"));
    assert!(rules_of(&request, "body.a~0b.*.*")?.contains("UnknownKeysRule"));
    assert!(rules_of(&request, "body.a~0b.*.*.x/y")?.contains("TypeRule::STRING"));
    assert!(rules_of(&request, "body.lists.*")?.contains("max:3"));
    assert!(rules_of(&request, "body.lists.*.*")?.contains("Position::Item"));
    assert!(
        !request.contains("'body.x/y.*' => [\n                'bail',\n                'nullable'")
    );

    Ok(())
}

#[test]
fn a_nullable_map_value_admits_null() -> TestResult {
    let request = create_task_request(
        vec![property("stamps", reference("Stamps"))],
        vec![schema(
            "Stamps",
            "map",
            (
                "values",
                json!({
                    "kind": "scalar", "type": "string", "format": "date-time",
                    "nullable": true, "refinements": {},
                }),
            ),
        )],
    )?;
    let stamps = rules_of(&request, "body.stamps.*")?;

    assert!(stamps.contains("'nullable'"), "{stamps}");
    assert!(stamps.contains("FormatRule"), "{stamps}");

    Ok(())
}

#[test]
fn a_map_that_holds_itself_is_refused() -> TestResult {
    let refused = create_task_request(
        vec![property("tree", reference("Tree"))],
        vec![schema("Tree", "map", ("values", reference("Tree")))],
    );
    let Err(failure) = refused else {
        return Err("a map that holds itself was generated".into());
    };

    assert!(
        failure.to_string().contains("schema.recursive"),
        "{failure}"
    );

    Ok(())
}

// The PHP runtime asks a right on an input member at the top level only, so a restricted member
// below a map must be refused by name and never generated.
#[test]
fn a_restricted_input_member_below_a_map_is_refused() -> TestResult {
    let mut document = create_task_document(
        vec![property("byName", reference("ByName"))],
        vec![
            schema("ByName", "map", ("values", reference("Item"))),
            schema(
                "Item",
                "object",
                ("properties", json!([property("x/y", string_type())])),
            ),
        ],
    )?;
    let operations = document
        .get_mut("operations")
        .and_then(Value::as_array_mut)
        .ok_or("the fixture has no operations")?;
    let create_task = operations
        .iter_mut()
        .find(|operation| operation.get("id") == Some(&json!("createTask")))
        .ok_or("the fixture has no createTask operation")?;

    create_task
        .get_mut("fieldRights")
        .and_then(Value::as_array_mut)
        .ok_or("createTask has no field rights")?
        .push(json!({
            "schema": "CreateTask", "pointer": "/byName/*/x~1y", "right": "tasks.read",
            "direction": "input", "inputPolicy": "reject",
            "derivedFrom": {
                "derivation": "fieldRight.restricted",
                "from": [{ "layer": "api", "pointer": "/access" }],
            },
        }));

    let Err(failure) = create_task_request_of(&document) else {
        return Err("a restricted member below a map was generated".into());
    };

    assert!(
        failure.to_string().contains("fieldRight.nestedPointer"),
        "{failure}"
    );

    Ok(())
}
