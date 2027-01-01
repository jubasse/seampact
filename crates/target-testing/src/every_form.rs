//! The reference contract with every form a server module writes, and the edits of an IR document it is made with.

use seampact_ir::ContractIr;
use serde_json::{Value, json};

use crate::{TestResult, json_at_mut, json_items_at_mut, reference_ir_with};

/// Past the length at which each statement of a reader breaks.
const LONGEST_OPERATION_NAME: usize = 60;
/// Past the length at which each statement about an error breaks.
const LONGEST_ERROR_CODE: usize = 64;

/// A plain text, as the type of a member.
#[must_use]
pub fn text() -> Value {
    json!({ "kind": "scalar", "type": "string", "refinements": {} })
}

/// The use of the schema `schema`, as the type of a member.
#[must_use]
pub fn reference(schema: &str) -> Value {
    json!({ "kind": "ref", "schema": schema })
}

/// The object `base` with the members of `added`, which replace its own.
#[must_use]
pub fn with_members(mut base: Value, added: &Value) -> Value {
    if let (Some(members), Some(added)) = (base.as_object_mut(), added.as_object()) {
        members.extend(added.clone());
    }

    base
}

/// The required member `name`, with the members of `presence` (`optional`, `docs`) in place of its own.
#[must_use]
pub fn property(name: &str, type_use: &Value, presence: &Value) -> Value {
    let required = json!({
        "name": name,
        "type": type_use,
        "optional": false,
        "nullable": false,
        "sensitive": false,
        "deprecated": false,
        "docs": {},
        "extensions": {},
        "origin": { "layer": "api", "pointer": "/schemas" },
    });

    with_members(required, presence)
}

/// Adds the schema `id`, whose name is made of `segments`, with the members of `form`.
///
/// # Errors
///
/// When `document` has no schemas.
pub fn add_schema(document: &mut Value, id: &str, segments: &[&str], form: &Value) -> TestResult {
    let common = json!({
        "id": id,
        "name": { "role": "schema", "segments": segments },
        "directions": ["input", "output"],
        "examples": [],
        "docs": {},
        "extensions": {},
        "origin": { "layer": "api", "pointer": "/schemas" },
    });

    json_at_mut(document, "/schemas")?
        .as_object_mut()
        .ok_or("the schemas are no object")?
        .insert(id.to_owned(), with_members(common, form));

    Ok(())
}

/// Adds the object schema `id`, whose name is made of `segments`, with these `properties`.
///
/// # Errors
///
/// When `document` has no schemas.
pub fn add_object(
    document: &mut Value,
    id: &str,
    segments: &[&str],
    properties: &[Value],
) -> TestResult {
    let form = json!({ "kind": "object", "properties": properties });

    add_schema(document, id, segments, &form)
}

/// Adds the enum `id`, whose name is made of `segments`.
///
/// # Errors
///
/// When the document has no object of enums.
pub fn add_enum(document: &mut Value, id: &str, segments: &[&str], values: &[&str]) -> TestResult {
    let enumeration = json!({
        "id": id,
        "name": { "role": "schema", "segments": segments },
        "values": values,
        "directions": ["input", "output"],
        "docs": {},
        "origin": { "layer": "api", "pointer": "/enums" },
    });

    json_at_mut(document, "/enums")?
        .as_object_mut()
        .ok_or("the enums are no object")?
        .insert(id.to_owned(), enumeration);

    Ok(())
}

/// Adds a declaration `id` to `collection`, copied from `base` with `added`.
///
/// # Errors
///
/// When the document has no such collection.
pub fn add_declaration(
    document: &mut Value,
    collection: &str,
    base: &str,
    id: &str,
    added: &Value,
) -> TestResult {
    let declarations = json_at_mut(document, collection)?;
    let declaration = with_members(
        with_members(declarations[base].clone(), added),
        &json!({ "id": id }),
    );

    declarations[id] = declaration;

    Ok(())
}

/// Adds `item` to the end of `list`, a JSON pointer into the document.
///
/// # Errors
///
/// When the pointer leads to no list.
pub fn push(document: &mut Value, list: &str, item: Value) -> TestResult {
    json_at_mut(document, list)?
        .as_array_mut()
        .ok_or("the member is no list")?
        .push(item);

    Ok(())
}

/// Writes docs that `rustdoc`, clippy and the compiler would each read as something else, on every type and member.
fn document_everything(document: &mut Value) -> TestResult {
    let docs = json!({
        "summary": "An [unknown item], <b>html</b> and https://example.test/docs.",
        "description": "- a list\nthat goes on\n\n\tan indented line\n\n```\nnot rust\n```\n\nA \u{202e}turn.",
    });

    for collection in [
        "/schemas",
        "/enums",
        "/errors",
        "/identities",
        "/scopes",
        "/rights",
        "/rules",
    ] {
        let declarations = json_at_mut(document, collection)?
            .as_object_mut()
            .ok_or("the declarations are no object")?;

        for declaration in declarations.values_mut() {
            declaration["docs"] = docs.clone();

            for members in ["properties", "variants"] {
                let members = declaration.get_mut(members).and_then(Value::as_array_mut);

                for member in members.into_iter().flatten() {
                    member["docs"] = docs.clone();
                }
            }
        }
    }

    Ok(())
}

/// A tag whose variant name breaks the call that reads it over several lines.
const LONG_VARIANT_TAG: &str = "notice.of.a.folder.whose.name.is.too.long.here.now.a";
/// The words of a type name too long to stay beside the equals sign that names its reader.
const LONG_TYPE_SEGMENTS: [&str; 15] = [
    "notice", "of", "a", "folder", "whose", "name", "is", "too", "long", "here", "now", "a", "for",
    "one", "lines",
];

/// Adds a folder that holds a folder, by itself and through a union: neither has a size without a box.
fn add_folders_and_notices(document: &mut Value) -> TestResult {
    let required = json!({});
    let optional = json!({ "optional": true });
    let optional_nullable = json!({ "optional": true, "nullable": true });
    let list = |items: Value| json!({ "kind": "array", "items": items });

    add_object(
        document,
        "Folder",
        &["folder"],
        &[
            property("parent", &reference("Folder"), &optional_nullable),
            property("children", &list(reference("Folder")), &required),
            property("lastNotice", &reference("Notice"), &optional),
        ],
    )?;
    add_object(document, "NoticeEmpty", &["notice", "empty"], &[])?;
    add_object(document, "NoticeLong", &LONG_TYPE_SEGMENTS, &[])?;
    add_object(
        document,
        "NoticeMoved",
        &["notice", "moved"],
        &[property("folder", &reference("Folder"), &required)],
    )?;
    add_schema(
        document,
        "Notice",
        &["notice"],
        &json!({
            "kind": "union",
            "tag": { "in": "body", "property": "kind" },
            "variants": [
                { "tag": "empty", "schema": "NoticeEmpty" },
                { "tag": "folder.moved", "schema": "NoticeMoved" },
                { "tag": "large", "schema": "NoticeLarge" },
                { "tag": LONG_VARIANT_TAG, "schema": "NoticeLong" },
            ],
        }),
    )?;
    add_object(
        document,
        "NoticeLarge",
        &["notice", "large"],
        &["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]
            .map(|name| property(name, &text(), &required)),
    )
}

/// The operation `id` of the IR `document`.
///
/// # Errors
///
/// When `document` has no such operation.
pub fn operation_mut<'document>(
    document: &'document mut Value,
    id: &str,
) -> TestResult<&'document mut Value> {
    json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or("the operations are no list")?
        .iter_mut()
        .find(|operation| operation.get("id").and_then(Value::as_str) == Some(id))
        .ok_or_else(|| format!("no operation '{id}'").into())
}

/// Gives a proof a body that has members, and a search with a body the two cursors of a list.
fn add_faulty_part_forms(document: &mut Value) -> TestResult {
    *json_at_mut(operation_mut(document, "purgeTask")?, "/input/schema")? = reference("CreateTask");

    let list = operation_mut(document, "listChannels")?;
    let paging = with_members(
        json_at_mut(list, "/paging")?.clone(),
        &json!({ "style": "bothWays" }),
    );
    let cursor = json_at_mut(list, "/params/query/0")?.clone();
    let limit = json_at_mut(list, "/params/query/1")?.clone();
    let named = |name: &str| with_members(cursor.clone(), &json!({ "name": name }));
    let query = json!([named("starting_after"), named("ending_before"), limit]);

    let search = operation_mut(document, "searchTasks")?;

    *search = with_members(search.clone(), &json!({ "paging": paging }));
    *json_at_mut(search, "/params/query")? = query;

    let request = json!([
        { "in": "query", "name": "starting_after", "role": "after" },
        { "in": "query", "name": "ending_before", "role": "before" },
        { "in": "query", "name": "limit", "role": "limit" },
    ]);
    let style = with_members(
        json_at_mut(document, "/pagings/cursor")?.clone(),
        &json!({ "id": "bothWays", "request": request }),
    );
    let pagings = json_at_mut(document, "/pagings")?;

    *pagings = with_members(pagings.clone(), &json!({ "bothWays": style }));

    Ok(())
}

/// Sets the one input member removed when its right is denied to a refused one.
///
/// # Errors
///
/// When `document` has no operations.
pub fn reject_stripped_fields(document: &mut Value) -> TestResult {
    let operations = json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or("the operations are no list")?;

    for operation in operations {
        let field_rights = operation["fieldRights"].as_array_mut();

        for field_right in field_rights.into_iter().flatten() {
            if field_right["inputPolicy"] == "strip" {
                field_right["inputPolicy"] = json!("reject");
            }
        }
    }

    Ok(())
}

/// Answers a list where the contract has a page, a form no module writes yet, and gives the headers of a creation to
/// its handler.
///
/// # Errors
///
/// When `document` has no operations.
pub fn answer_every_written_form(document: &mut Value) -> TestResult {
    let operations = json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or("the operations are no list")?;

    for operation in operations {
        for response in operation["responses"].as_array_mut().into_iter().flatten() {
            if response["shape"] == "page" {
                response["shape"] = json!("list");
            }
        }
    }

    let creation = json_at_mut(operation_mut(document, "createTask")?, "/responses/0")?;
    let header = |name: &str, scalar: &str, required: bool| {
        json!({
            "name": name,
            "type": { "kind": "scalar", "type": scalar, "refinements": {} },
            "required": required,
        })
    };

    creation["docs"] = json!({ "summary": "The task and where it is." });
    creation["headers"]
        .as_array_mut()
        .ok_or("the headers are no list")?
        .extend([
            header("Location", "string", true),
            header("X-Rank", "integer", false),
            header("X-First", "boolean", false),
        ]);

    Ok(())
}

/// Declares the error `code`, with the members of `declared`, and gives it to a search. A `params` that is `null` leaves
/// it without parameters.
fn add_error(document: &mut Value, code: &str, declared: &Value) -> TestResult {
    let limited = json_at_mut(document, "/errors/api.rate_limited")?.clone();
    let mut declaration = with_members(limited, declared);

    *json_at_mut(&mut declaration, "/code")? = json!(code);

    if json_at_mut(&mut declaration, "/params")?.is_null() {
        declaration
            .as_object_mut()
            .ok_or("an error is no object")?
            .remove("params");
    }

    json_at_mut(document, "/errors")?
        .as_object_mut()
        .ok_or("the errors are no object")?
        .insert(code.to_owned(), declaration);

    let origin = json!({ "layer": "api", "pointer": "/errors" });

    json_items_at_mut(operation_mut(document, "searchTasks")?, "/errors")?
        .push(json!({ "code": code, "origin": origin }));

    Ok(())
}

/// The error of a creation that tells how long to wait.
fn limited_error(document: &mut Value) -> TestResult<Value> {
    let error = json_items_at_mut(operation_mut(document, "createTask")?, "/errors")?
        .iter()
        .find(|error| error.get("retryHeader").is_some())
        .ok_or("no error has a delay")?;

    Ok(error.clone())
}

/// Gives a search an error code of each form a constant takes, with parameters and without. A health check answers no
/// declared error.
fn add_every_error_form(document: &mut Value) -> TestResult {
    let added = [
        (
            "quota.reached",
            json!({ "title": "The quota is \"used\".", "noStore": true }),
        ),
        (
            "quota.titled",
            json!({ "title": "A title that takes more than the sixty columns a call may have", "params": null }),
        ),
        ("quota.secret", json!({ "noStore": true, "params": null })),
        ("quota.short", json!({ "params": "FewParams" })),
        ("quota.long", json!({ "params": "ManyParams" })),
        ("quota.internal", json!({ "params": null })),
        // A variant spelt as its constant: one word with a digit, or one letter.
        ("E429", json!({})),
        ("x", json!({})),
        // A variant in capitals, one letter per word.
        ("a.b.c", json!({ "params": null })),
    ];

    let required = json!({});
    let short_names = [
        "one", "two", "three", "four", "five", "six", "seven", "eight",
    ];
    let few = short_names[..2]
        .iter()
        .map(|name| property(name, &text(), &required));
    let many = short_names
        .iter()
        .flat_map(|name| [(*name).to_owned(), format!("{name}s")])
        .map(|name| property(&name, &text(), &required));

    add_object(
        document,
        "FewParams",
        &["few", "params"],
        &few.collect::<Vec<_>>(),
    )?;
    add_object(
        document,
        "ManyParams",
        &["many", "params"],
        &many.collect::<Vec<_>>(),
    )?;

    for (code, declared) in added {
        add_error(document, code, &declared)?;
    }

    let limited = limited_error(document)?;
    let mut waiting = with_members(limited.clone(), &json!({ "code": "quota.reached" }));

    *json_at_mut(&mut waiting, "/retryHeader/unit")? = json!("ms");

    let purge_errors = json_at_mut(operation_mut(document, "purgeTask")?, "/errors")?
        .as_array_mut()
        .ok_or("the errors are no list")?;

    purge_errors.push(waiting);

    for code in ["E429", "x"] {
        purge_errors.push(with_members(limited.clone(), &json!({ "code": code })));
    }

    *json_at_mut(operation_mut(document, "health")?, "/errors")? = json!([]);

    Ok(())
}

/// Names operations like the runtime functions their readers call.
fn name_operations_like_functions(document: &mut Value) -> TestResult {
    for (id, segments) in [
        ("getChannel", ["build", "value"]),
        ("getDraft", ["is", "uuid"]),
    ] {
        *json_at_mut(operation_mut(document, id)?, "/name/segments")? = json!(segments);
    }

    Ok(())
}

/// The reference contract, with the forms it does not hold and without those no server module writes.
///
/// # Errors
///
/// When the reference contract cannot be read or no longer holds what an added form starts from.
pub fn contract_with_every_form() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        add_every_form(document)?;
        document_everything(document)
    })
}

/// [`contract_with_every_form`], with names of every length: a formatter such as `rustfmt` breaks a line according to
/// the room they leave.
///
/// # Errors
///
/// When the reference contract cannot be read or no longer holds what an added form starts from.
pub fn contract_with_every_form_and_length() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        add_every_form(document)?;
        add_every_name_length(document)?;
        add_every_operation_length(document)?;
        add_every_access_name(document)?;
        add_operations_with_nested_bodies(document)?;
        add_every_error_length(document)?;
        document_everything(document)
    })
}

fn add_every_form(document: &mut Value) -> TestResult {
    let required = json!({});
    let optional = json!({ "optional": true });
    let nullable = json!({ "nullable": true });
    let optional_nullable = json!({ "optional": true, "nullable": true });
    let sensitive = json!({ "sensitive": true, "optional": true });
    let opaque = json!({
        "kind": "opaque",
        "reason": "Kept as the sender wrote it.",
        "origin": { "layer": "api", "pointer": "/schemas" },
    });
    let list = |items: Value| json!({ "kind": "array", "items": items });
    let nullable_text = with_members(text(), &nullable);

    add_object(
        document,
        "Presence",
        &["presence"],
        &[
            property("type", &text(), &required),
            property("firstName", &text(), &optional),
            property("lastName", &text(), &nullable),
            property("nick\"name", &text(), &optional_nullable),
            property("aliases", &list(nullable_text), &required),
            property("payload", &opaque, &nullable),
            property("lastPayload", &opaque, &optional_nullable),
        ],
    )?;
    add_object(
        document,
        "Vault",
        &["vault"],
        &[
            property("owner", &text(), &json!({ "deprecated": true })),
            property("streamKey", &text(), &sensitive),
            property(
                "aSensitiveMemberWhoseNameIsLongEnoughToBreakACall",
                &text(),
                &sensitive,
            ),
        ],
    )?;
    add_folders_and_notices(document)?;
    add_enum(
        document,
        "DueState",
        &["due", "state"],
        &["due_today", "due_soon", "due_never"],
    )?;

    add_object(
        document,
        "LongNames",
        &[
            "a", "schema", "whose", "name", "is", "as", "long", "as", "the", "one", "of", "a",
        ],
        &[
            property(
                "aMemberWhoseNameLeavesNoRoomForItsTypeOnTheLineItStartsWhateverYouDo",
                &reference("LongNames"),
                &optional_nullable,
            ),
            property("aMemberOfOrdinaryLength", &text(), &optional),
        ],
    )?;

    reject_stripped_fields(document)?;
    answer_every_written_form(document)?;
    add_faulty_part_forms(document)?;
    name_operations_like_functions(document)?;
    add_every_error_form(document)
}

/// The names of the objects of one member, whose names have the lengths 1 to 10.
const SHORT_NAME_SEGMENTS: [&str; 10] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];

/// Adds objects whose member names have every length from 1 to 80, for each shape of the statement that reads one:
/// `rustfmt` breaks a statement according to the room its name leaves.
fn add_every_name_length(document: &mut Value) -> TestResult {
    let lengths = 1..=80;
    let required = json!({});
    let optional_nullable = json!({ "optional": true, "nullable": true });
    let checked = json!({ "kind": "scalar", "type": "string", "refinements": { "minLength": 2 } });
    let nested = json!({
        "kind": "array",
        "items": { "kind": "array", "items": reference("Folder"), "maxItems": 2 },
    });
    let shapes = [
        ("PlainNames", "plain", &text(), &required),
        ("CheckedNames", "checked", &checked, &optional_nullable),
        ("NestedNames", "nested", &nested, &optional_nullable),
        ("ReferredNames", "referred", &reference("Folder"), &required),
    ];

    for (id, segment, type_use, presence) in shapes {
        let properties: Vec<Value> = lengths
            .clone()
            .map(|length| property(&"m".repeat(length), type_use, presence))
            .collect();

        add_object(document, id, &[segment, "names"], &properties)?;
    }

    // One member alone: the conversion of its object stays on one line while the name is short.
    for (length, segment) in SHORT_NAME_SEGMENTS.iter().enumerate() {
        let member = property(&"m".repeat(length + 1), &text(), &required);

        add_object(
            document,
            &format!("Only{segment}"),
            &["only", segment],
            &[member],
        )?;
    }

    Ok(())
}

/// Adds an operation of each length a name may have.
fn add_every_operation_length(document: &mut Value) -> TestResult {
    let archive = operation_mut(document, "archiveTask")?.clone();
    let operations = json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or("the operations are no list")?;

    for length in 1..=LONGEST_OPERATION_NAME {
        let name = "x".repeat(length);
        let mut operation = with_members(archive.clone(), &json!({ "id": name }));

        *json_at_mut(&mut operation, "/name/segments")? = json!([name]);
        operations.push(operation);
    }

    Ok(())
}

/// Gives each operation [`add_every_operation_length`] adds a scope, a right and a rule of the same name.
fn add_every_access_name(document: &mut Value) -> TestResult {
    let origin = json!({ "layer": "api", "pointer": "/surfaces" });

    for length in 1..=LONGEST_OPERATION_NAME {
        let name = "x".repeat(length);

        add_declaration(document, "/scopes", "channel", &name, &json!({}))?;
        add_declaration(document, "/rights", "tasks.update", &name, &json!({}))?;
        add_declaration(document, "/rules", "recentAuth", &name, &json!({}))?;

        let operation = operation_mut(document, &name)?;
        let in_path = |parameter: &str| json!({ "in": "path", "name": parameter });
        let scope = json!({ "scope": name, "source": in_path("channelId"), "origin": origin });
        let subject = json!({ "source": in_path("taskId"), "defaulted": true });

        // The right of these fields would hold the scope of every operation.
        *json_at_mut(operation, "/fieldRights")? = json!([]);
        push(operation, "/scopes", scope)?;
        push(
            operation,
            "/requires",
            json!({ "kind": "right", "right": name, "subject": subject }),
        )?;
        push(
            operation,
            "/requires",
            json!({ "kind": "rule", "rule": name, "params": { "intent": "purge_task" } }),
        )?;
    }

    Ok(())
}

/// Adds an operation whose body holds objects and itself, one whose body holds every member name, and one whose method
/// reads as a constructor.
fn add_operations_with_nested_bodies(document: &mut Value) -> TestResult {
    let required = json!({});
    let optional = json!({ "optional": true });
    let list = |items: Value| json!({ "kind": "array", "items": items });

    add_object(
        document,
        "ShelfOwner",
        &["shelf", "owner"],
        &[property("displayName", &text(), &required)],
    )?;
    add_object(
        document,
        "Shelf",
        &["shelf"],
        &[
            property("shelfName", &text(), &required),
            property("a/b~c", &text(), &optional),
            property("owner", &reference("ShelfOwner"), &required),
            property("subShelves", &list(reference("Shelf")), &required),
            property("ownerRows", &list(list(reference("ShelfOwner"))), &optional),
            property("lastNotice", &reference("Notice"), &optional),
        ],
    )?;

    let named = ["PlainNames", "CheckedNames", "NestedNames", "ReferredNames"];
    let every_name: Vec<Value> = named
        .into_iter()
        .map(|id| property(id, &reference(id), &required))
        .chain(SHORT_NAME_SEGMENTS.map(|segment| {
            let id = format!("Only{segment}");

            property(&id, &reference(&id), &required)
        }))
        .collect();

    add_object(document, "EveryName", &["every", "name"], &every_name)?;
    add_object(
        document,
        "NothingAtAll",
        &["nothing", "at", "all"],
        &[
            property("long", &reference("NoticeLong"), &required),
            property("longs", &list(reference("NoticeLong")), &required),
        ],
    )?;

    let update = operation_mut(document, "updateTask")?.clone();
    let operations = json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or("the operations are no list")?;

    for (id, segments, body) in [
        ("arrangeShelf", ["arrange", "shelf"], "Shelf"),
        ("arrangeNames", ["arrange", "names"], "EveryName"),
        ("fromTemplate", ["from", "template"], "NothingAtAll"),
    ] {
        let mut operation = with_members(update.clone(), &json!({ "id": id, "fieldRights": [] }));

        *json_at_mut(&mut operation, "/name/segments")? = json!(segments);
        *json_at_mut(&mut operation, "/input/schema")? = reference(body);
        operations.push(operation);
    }

    Ok(())
}

/// Gives a search an error code of each length a code may have, with parameters and without, and a proof the longest.
fn add_every_error_length(document: &mut Value) -> TestResult {
    let long_prefix = "cc.dd.ee.ff.gg.hh.";

    for (prefix, declared) in [
        ("a.", json!({ "params": null })),
        ("b.", json!({})),
        (long_prefix, json!({})),
    ] {
        for length in 1..=LONGEST_ERROR_CODE - prefix.len() {
            add_error(
                document,
                &format!("{prefix}{}", "x".repeat(length)),
                &declared,
            )?;
        }
    }

    let longest = format!(
        "{long_prefix}{}",
        "x".repeat(LONGEST_ERROR_CODE - long_prefix.len())
    );
    let limited = limited_error(document)?;

    json_items_at_mut(operation_mut(document, "purgeTask")?, "/errors")?
        .push(with_members(limited, &json!({ "code": longest })));

    Ok(())
}

/// A slot template of a paging style.
fn slot(name: &str) -> Value {
    json!({ "kind": "slot", "slot": name, "path": [] })
}

/// Edits the paging contract to a style of each position and every part a style writes beside its body.
///
/// # Errors
///
/// When the contract is not the paging reference one.
pub fn add_paging_positions(document: &mut Value) -> TestResult {
    let request = json!([
        { "in": "query", "name": "since", "role": "offset" },
        { "in": "query", "name": "limit", "role": "limit" },
    ]);
    let offset = with_members(
        json_at_mut(document, "/pagings/cappedPages")?.clone(),
        &json!({ "id": "skipped", "position": "offset", "request": request }),
    );

    let pagings = json_at_mut(document, "/pagings")?;

    *pagings = with_members(pagings.clone(), &json!({ "skipped": offset }));
    *json_at_mut(operation_mut(document, "listEvents")?, "/paging/style")? = json!("skipped");

    let capped = json_at_mut(document, "/pagings/cappedPages")?;
    let links = ["self", "first", "previous", "next", "last"]
        .map(|role| json!({ "rel": role, "role": role }));

    *json_at_mut(capped, "/handlerResult")? = json!(["total", "more"]);
    *json_at_mut(capped, "/response/headers")? =
        json!([{ "name": "X-Total", "value": slot("total") }]);
    *json_at_mut(capped, "/response/links")? = json!(links);

    let changes = json_at_mut(document, "/pagings/changes")?;

    *json_at_mut(changes, "/absent")? = json!("null");
    *json_at_mut(changes, "/response/meta")? = json!([{ "name": "shown", "value": slot("limit") }]);
    push(
        changes,
        "/response/body/members",
        json!({ "name": { "kind": "text", "text": "meta" }, "value": slot("meta") }),
    )?;

    *json_at_mut(document, "/pagings/stripeList/handlerResult")? =
        json!(["nextCursor", "previousCursor", "more"]);

    Ok(())
}
