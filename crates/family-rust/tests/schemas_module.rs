//! The `schemas` and `operations` modules over the reference contract with every form it writes added: `rustfmt` leaves it as it is,
//! clippy accepts it, and it reads and writes the contract's JSON (`compiled/wire_names.rs`). Its `validate` module
//! answers whole requests (`compiled/requests.rs`), and that of the agreement contract its table (`compiled/readers.rs`),
//! both as the Node validators do. Its `rules` module takes the rules of an app (`compiled/rules.rs`),
//! and the `hooks` module of the reference contract its access hooks (`compiled/hooks.rs`), whose principals its
//! `validate` module checks (`compiled/principals.rs`).

mod agreement;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use seampact_family_rust::{
    MODULE_LINTS, hooks_module, operations_module, rules_module, rust_names, schemas_module,
    validate_module,
};
use seampact_ir::ContractIr;
use seampact_plan::server_forms::Refusals;
use seampact_target::{Refusal, TargetId};
use seampact_target_testing::{TestResult, json_at_mut, reference_ir, reference_ir_with};
use serde_json::{Value, json};

const RUNTIME_CRATE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rust/seampact-runtime");
const RUNTIME_LOCK_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rust/Cargo.lock");
const WIRE_NAMES_TEST: &str = include_str!("compiled/wire_names.rs");
const READERS_TEST: &str = include_str!("compiled/readers.rs");
const REQUESTS_TEST: &str = include_str!("compiled/requests.rs");
const OUTCOMES_TEST: &str = include_str!("compiled/outcomes.rs");
const RULES_TEST: &str = include_str!("compiled/rules.rs");
const PRINCIPALS_TEST: &str = include_str!("compiled/principals.rs");
const HOOKS_TEST: &str = include_str!("compiled/hooks.rs");
/// The view of a request a framework's crate gives the hooks, which a small crate stands for here.
const REQUEST_VIEW: &str = "::framework_view::HookRequest";
const FRAMEWORK_VIEW: &str = "\
/// The view of a request.
#[derive(Clone, Copy, Debug)]
pub struct HookRequest<'request> {
    /// The path of the request.
    pub path: &'request str,
}
";
/// Appended to the `operations` module of the contract with every form, whose conversions are not public.
const OUTCOMES_MODULE: &str = "
#[cfg(test)]
mod outcomes_test {
    include!(\"outcomes.rs\");
}
";
/// Appended to the `validate` module of the contract with every form, whose functions are not public.
const REQUESTS_MODULE: &str = "
#[cfg(test)]
mod requests_test {
    include!(\"requests.rs\");
}
";
/// Appended to the `validate` module of the agreement contract, whose readers are private to its api.
const READERS_MODULE: &str = "
#[cfg(test)]
mod readers_test {
    include!(\"readers.rs\");
    include!(\"table_rows.rs\");
}
";
/// The generated module in a private module of an app, where clippy also reads the names and sizes of its enums.
/// Past the length at which each statement of a reader breaks.
const LONGEST_OPERATION_NAME: usize = 60;
/// Past the length at which each statement about an error breaks.
const LONGEST_ERROR_CODE: usize = 64;
const APP: &str = "#[path = \"lib.rs\"]\nmod generated;\n\nfn main() {}\n";

fn text() -> Value {
    json!({ "kind": "scalar", "type": "string", "refinements": {} })
}

fn reference(schema: &str) -> Value {
    json!({ "kind": "ref", "schema": schema })
}

/// The object `base` with the members of `added`, which replace its own.
fn with_members(mut base: Value, added: &Value) -> Value {
    if let (Some(members), Some(added)) = (base.as_object_mut(), added.as_object()) {
        members.extend(added.clone());
    }

    base
}

fn property(name: &str, type_use: &Value, presence: &Value) -> Value {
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
fn add_schema(document: &mut Value, id: &str, segments: &[&str], form: &Value) -> TestResult {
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

fn add_object(
    document: &mut Value,
    id: &str,
    segments: &[&str],
    properties: &[Value],
) -> TestResult {
    let form = json!({ "kind": "object", "properties": properties });

    add_schema(document, id, segments, &form)
}

/// Adds the enum `id`, whose name is made of `segments`.
fn add_enum(document: &mut Value, id: &str, segments: &[&str], values: &[&str]) -> TestResult {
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

fn operation_mut<'document>(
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

/// Names an operation like a runtime function its readers call, and adds one of each length a name may have.
fn add_every_operation_name(document: &mut Value) -> TestResult {
    for (id, segments) in [
        ("getChannel", ["build", "value"]),
        ("getDraft", ["is", "uuid"]),
    ] {
        *json_at_mut(operation_mut(document, id)?, "/name/segments")? = json!(segments);
    }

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

/// Adds a declaration `id` to `collection`, copied from `base` with `added`.
fn add_declaration(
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

/// Gives each operation `add_every_operation_name` adds a scope, a right and a rule of the same name.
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

fn push(document: &mut Value, list: &str, item: Value) -> TestResult {
    json_at_mut(document, list)?
        .as_array_mut()
        .ok_or("the member is no list")?
        .push(item);

    Ok(())
}

/// Gives the principal of the webhooks members the boundary checks: a sensitive one, and types no request has.
fn add_principal_members(document: &mut Value) -> TestResult {
    let required = json!({});
    let sensitive = json!({ "optional": true, "sensitive": true });
    let list = |items: Value| json!({ "kind": "array", "items": items });
    let plan = json!({ "kind": "enum", "enum": "WebhookPlan" });
    let secret = json!({ "kind": "scalar", "type": "string", "refinements": { "minLength": 8 } });
    let seats = json!({ "kind": "scalar", "type": "integer", "refinements": { "minimum": "1" } });

    add_enum(
        document,
        "WebhookPlan",
        &["webhook", "plan"],
        &["monthly", "yearly"],
    )?;
    add_object(
        document,
        "WebhookSender",
        &["webhook", "sender"],
        &[property("seats", &seats, &required)],
    )?;

    for added in ["/enums/WebhookPlan", "/schemas/WebhookSender"] {
        json_at_mut(document, added)?["directions"] = json!(["output"]);
    }

    for member in [
        property("signingSecret", &secret, &sensitive),
        property("plans", &list(plan), &required),
        property("senders", &list(reference("WebhookSender")), &required),
    ] {
        push(document, "/schemas/WebhookCaller/properties", member)?;
    }

    Ok(())
}

/// The reference contract with a right that a public operation asks too, and a principal of several members.
fn contract_with_a_guest() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        add_principal_members(document)?;
        reject_stripped_fields(document)?;
        answer_every_written_form(document)?;
        add_declaration(document, "/rights", "tasks.seeEffort", "visits", &json!({}))?;

        let subject = json!({ "source": { "in": "path", "name": "taskId" }, "defaulted": true });

        push(
            operation_mut(document, "getTask")?,
            "/requires",
            json!({ "kind": "right", "right": "visits", "subject": subject }),
        )?;
        push(
            operation_mut(document, "health")?,
            "/requires",
            json!({ "kind": "right", "right": "visits" }),
        )
    })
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

/// Sets the one input member removed when its right is denied to a refused one.
fn reject_stripped_fields(document: &mut Value) -> TestResult {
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
fn answer_every_written_form(document: &mut Value) -> TestResult {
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

/// Gives a search an error code of each form a constant takes, and one of each length a code may have, with parameters
/// and without. A health check answers no declared error.
fn add_every_error_form(document: &mut Value) -> TestResult {
    let limited = json_at_mut(document, "/errors/api.rate_limited")?.clone();
    let mut added = Vec::new();

    for (code, declared) in [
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
    ] {
        added.push((code.to_owned(), declared));
    }

    for (prefix, declared) in [
        ("a.", json!({ "params": null })),
        ("b.", json!({})),
        ("cc.dd.ee.ff.gg.hh.", json!({})),
    ] {
        for length in 1..=LONGEST_ERROR_CODE - prefix.len() {
            added.push((format!("{prefix}{}", "x".repeat(length)), declared.clone()));
        }
    }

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
        let mut declaration = with_members(limited.clone(), &declared);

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
            .insert(code.clone(), declaration);

        let origin = json!({ "layer": "api", "pointer": "/errors" });

        json_at_mut(operation_mut(document, "searchTasks")?, "/errors")?
            .as_array_mut()
            .ok_or("the errors are no list")?
            .push(json!({ "code": code, "origin": origin }));
    }

    let limited = json_at_mut(operation_mut(document, "createTask")?, "/errors")?
        .as_array()
        .and_then(|errors| {
            errors
                .iter()
                .find(|error| error.get("retryHeader").is_some())
        })
        .ok_or("no error has a delay")?
        .clone();
    let mut waiting = with_members(limited.clone(), &json!({ "code": "quota.reached" }));

    *json_at_mut(&mut waiting, "/retryHeader/unit")? = json!("ms");

    let purge_errors = json_at_mut(operation_mut(document, "purgeTask")?, "/errors")?
        .as_array_mut()
        .ok_or("the errors are no list")?;

    purge_errors.push(waiting);

    let longest = format!("cc.dd.ee.ff.gg.hh.{}", "x".repeat(LONGEST_ERROR_CODE - 18));

    for code in ["E429", "x", &longest] {
        purge_errors.push(with_members(limited.clone(), &json!({ "code": code })));
    }

    *json_at_mut(operation_mut(document, "health")?, "/errors")? = json!([]);

    Ok(())
}

/// The reference contract, with the forms it does not hold and without those no module writes.
fn contract_with_every_form() -> TestResult<ContractIr> {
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

    reference_ir_with("tasks", |document| {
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
        add_every_name_length(document)?;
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
        add_every_operation_name(document)?;
        add_every_access_name(document)?;
        add_operations_with_nested_bodies(document)?;
        add_every_error_form(document)?;
        document_everything(document)
    })
}

fn printed_schemas(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let text = schemas_module(ir, &names, &mut refusals);

    Ok((text, refusals.into_refusals()))
}

fn printed_operations(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let text = operations_module(ir, &names, &mut refusals);

    Ok((text, refusals.into_refusals()))
}

fn printed_hooks(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let text = hooks_module(ir, &names, REQUEST_VIEW, &mut refusals);

    Ok((text, refusals.into_refusals()))
}

/// The `validate` module of `ir`, whose readers the test of the crate reaches through `read_body`.
fn printed_validation(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let text = validate_module(ir, &names, &mut refusals)?;

    Ok((text, refusals.into_refusals()))
}

/// The codes and places of the refusals both modules of `ir` give, through one list as a target does.
fn refused_by_both_modules(ir: &ContractIr) -> TestResult<Vec<(String, String)>> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;

    schemas_module(ir, &names, &mut refusals);
    validate_module(ir, &names, &mut refusals)?;

    Ok(refusals
        .into_refusals()
        .into_iter()
        .map(|refusal| {
            (
                refusal.code.as_str().to_owned(),
                refusal.member.unwrap_or_default(),
            )
        })
        .collect())
}

fn assert_succeeds(what: &str, output: &Output) {
    assert!(
        output.status.success(),
        "{what} failed:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The modules generated from a contract.
struct Modules {
    schemas: String,
    operations: String,
    validation: String,
    rules: String,
    hooks: String,
}

fn printed_modules(ir: &ContractIr) -> TestResult<Modules> {
    let (schemas, refusals) = printed_schemas(ir)?;

    assert_eq!(refusals, []);

    let (operations, refusals) = printed_operations(ir)?;

    assert_eq!(refusals, []);

    let (validation, refusals) = printed_validation(ir)?;

    assert_eq!(refusals, []);

    let (hooks, refusals) = printed_hooks(ir)?;

    assert_eq!(refusals, []);

    let mut refusals = Refusals::new(TargetId::new("axum"));
    let rules = rules_module(ir, &rust_names(ir, &mut refusals)?);

    Ok(Modules {
        schemas,
        operations,
        validation,
        rules,
        hooks,
    })
}

/// A crate that uses the runtime of this repository, under its lock file: the modules of the contract with every form
/// at its root, those of the agreement contract in `agreement`, with the tests of its readers, and those of the contract
/// with a guest but its rules in `access`, with the tests of its principals.
fn crate_with(
    every_form: &Modules,
    agreed: &Modules,
    with_guest: &Modules,
    table_rows: &str,
) -> TestResult<PathBuf> {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("schemas-crate");
    let manifest = format!(
        "[package]\nname = \"generated-schemas\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
         [dependencies]\nseampact-runtime = {{ path = {RUNTIME_CRATE:?} }}\n\
         framework-view = {{ path = \"framework-view\" }}\n\
         serde = {{ version = \"1\", features = [\"derive\"] }}\nserde_json = \"1\"\n\n\
         [dev-dependencies]\nseampact-runtime = {{ path = {RUNTIME_CRATE:?}, features = [\"validator\"] }}\n\
         validator = {{ version = \"0.21\", features = [\"derive\"] }}\n\n[workspace]\n"
    );

    fs::create_dir_all(root.join("src/agreement"))?;
    fs::create_dir_all(root.join("src/access"))?;
    fs::create_dir_all(root.join("framework-view/src"))?;
    fs::create_dir_all(root.join("tests"))?;
    fs::write(
        root.join("framework-view/Cargo.toml"),
        "[package]\nname = \"framework-view\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    )?;
    fs::write(root.join("framework-view/src/lib.rs"), FRAMEWORK_VIEW)?;
    fs::write(root.join("Cargo.toml"), manifest)?;
    fs::copy(RUNTIME_LOCK_FILE, root.join("Cargo.lock"))?;
    fs::write(
        root.join("src/lib.rs"),
        format!(
            "{MODULE_LINTS}\npub mod access;\nmod agreement;\npub mod hooks;\npub mod operations;\npub mod rules;\npub mod schemas;\nmod validate;\n"
        ),
    )?;
    fs::write(root.join("src/main.rs"), APP)?;
    fs::write(root.join("src/schemas.rs"), &every_form.schemas)?;
    fs::write(
        root.join("src/operations.rs"),
        format!("{}{OUTCOMES_MODULE}", every_form.operations),
    )?;
    fs::write(root.join("src/outcomes.rs"), OUTCOMES_TEST)?;
    fs::write(
        root.join("src/validate.rs"),
        format!("{}{REQUESTS_MODULE}", every_form.validation),
    )?;
    fs::write(root.join("src/requests.rs"), REQUESTS_TEST)?;
    fs::write(root.join("src/rules.rs"), &every_form.rules)?;
    fs::write(root.join("tests/rules.rs"), RULES_TEST)?;
    fs::write(root.join("src/hooks.rs"), &every_form.hooks)?;
    fs::write(
        root.join("src/access/mod.rs"),
        "pub mod hooks;\npub mod operations;\n#[cfg(test)]\nmod principals;\npub mod schemas;\nmod validate;\n",
    )?;
    fs::write(root.join("src/access/hooks.rs"), &with_guest.hooks)?;
    fs::write(
        root.join("src/access/operations.rs"),
        &with_guest.operations,
    )?;
    fs::write(root.join("src/access/schemas.rs"), &with_guest.schemas)?;
    fs::write(root.join("src/access/validate.rs"), &with_guest.validation)?;
    fs::write(root.join("src/access/principals.rs"), PRINCIPALS_TEST)?;
    fs::write(root.join("tests/hooks.rs"), HOOKS_TEST)?;
    fs::write(
        root.join("src/agreement/mod.rs"),
        "pub mod operations;\npub mod rules;\npub mod schemas;\nmod validate;\n",
    )?;
    fs::write(root.join("src/agreement/rules.rs"), &agreed.rules)?;
    fs::write(root.join("src/agreement/operations.rs"), &agreed.operations)?;
    fs::write(root.join("src/agreement/schemas.rs"), &agreed.schemas)?;
    fs::write(
        root.join("src/agreement/validate.rs"),
        format!("{}{READERS_MODULE}", agreed.validation),
    )?;
    fs::write(root.join("src/agreement/readers.rs"), READERS_TEST)?;
    fs::write(root.join("src/agreement/table_rows.rs"), table_rows)?;
    fs::write(root.join("tests/wire_names.rs"), WIRE_NAMES_TEST)?;

    Ok(root)
}

/// `cargo doc` of the crate, where a warning is an error.
fn cargo_doc(root: &Path) -> std::io::Result<Output> {
    Command::new("cargo")
        .args(["doc", "--no-deps", "--lib"])
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env("RUSTDOCFLAGS", "-D warnings")
        .output()
}

fn cargo(root: &Path, arguments: &[&str]) -> std::io::Result<Output> {
    Command::new("cargo")
        .args(arguments)
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env_remove("RUSTFLAGS")
        .output()
}

#[test]
fn the_schemas_compile_and_keep_the_contract_s_json() -> TestResult {
    let every_form = printed_modules(&contract_with_every_form()?)?;
    let agreed = printed_modules(&agreement::agreement_ir()?)?;
    let with_guest = printed_modules(&contract_with_a_guest()?)?;
    let table_rows = agreement::table_rows()?.source;
    let root = crate_with(&every_form, &agreed, &with_guest, &table_rows)?;
    let formatting = Command::new("rustfmt")
        .args([
            "--edition",
            "2024",
            "--check",
            "src/schemas.rs",
            "src/operations.rs",
            "src/rules.rs",
            "src/hooks.rs",
            "src/access/hooks.rs",
            "src/access/validate.rs",
            "src/validate.rs",
            "src/agreement/rules.rs",
            "src/agreement/schemas.rs",
            "src/agreement/validate.rs",
        ])
        .current_dir(&root)
        .output()?;

    assert_succeeds("rustfmt --check", &formatting);

    let lints = ["clippy", "--all-targets", "--", "-D", "warnings"];

    assert_succeeds("cargo clippy", &cargo(&root, &lints)?);
    assert_succeeds("cargo doc", &cargo_doc(&root)?);
    assert_succeeds("cargo test", &cargo(&root, &["test"])?);

    Ok(())
}

#[test]
fn the_table_rows_run_but_for_those_of_forms_no_app_needs_yet() -> TestResult {
    let rows = agreement::table_rows()?;

    assert_eq!(rows.run, 145);
    assert_eq!(
        rows.left_out.into_iter().collect::<Vec<_>>(),
        [
            ("format date", 8),
            ("format decimal", 8),
            ("format email", 9),
            ("format int64", 7),
            ("format uri", 7),
            ("format uri-reference", 5),
            ("map", 5),
            ("narrowed enum", 3),
            ("output direction, which serde writes", 15),
            ("root list, which has no type in `schemas`", 6),
            ("unknown keys ignored", 7),
            ("unknown keys kept", 4),
        ]
    );

    Ok(())
}

#[test]
fn the_reference_contract_has_the_types_of_its_schemas() -> TestResult {
    let (schemas, refusals) = printed_schemas(&reference_ir("tasks")?)?;

    assert_eq!(refusals, []);

    let expected = r#"
#[derive(Clone, Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
pub struct UpdateTask {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
"#;

    assert!(schemas.contains(expected), "{schemas}");

    Ok(())
}

/// What `written` holds between `start` and the next line that is `}`.
fn item<'text>(written: &'text str, start: &str) -> TestResult<&'text str> {
    let after = written
        .split_once(start)
        .ok_or_else(|| format!("no '{start}' in {written}"))?
        .1;

    Ok(after
        .split_once("\n}\n")
        .ok_or_else(|| format!("'{start}' has no end"))?
        .0)
}

#[test]
fn an_input_holds_the_parts_its_handler_reads() -> TestResult {
    let ir = contract_with_every_form()?;
    let (operations, refusals) = printed_operations(&ir)?;

    assert_eq!(refusals, []);

    let expected = "
    pub path: UpdateTaskPath,
    pub headers: UpdateTaskHeaders,
    pub body: schemas::UpdateTask,";

    assert_eq!(item(&operations, "pub struct UpdateTaskInput {")?, expected);

    // The credentials stay at the boundary.
    let expected = "\n    pub idempotency_key: String,";

    assert_eq!(
        item(&operations, "pub struct UpdateTaskHeaders {")?,
        expected
    );

    let expected = "
    pub state: Option<Vec<schemas::TaskState>>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub sort: Option<Vec<String>>,";

    assert_eq!(item(&operations, "pub struct ListTasksQuery {")?, expected);
    assert!(
        operations.contains("pub struct HealthInput {}\n"),
        "{operations}"
    );

    Ok(())
}

#[test]
fn an_operation_takes_rules_when_its_handler_reads_an_input_the_app_owns() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let relayed = json!({ "kind": "operation", "api": "upstream", "id": "getDraft" });

        let draft = operation_mut(document, "getDraft")?;

        *draft = with_members(draft.clone(), &json!({ "relays": relayed }));

        Ok(())
    })?;
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let rules = rules_module(&ir, &rust_names(&ir, &mut refusals)?);

    assert!(rules.contains("fn update_task("), "{rules}");

    for left_out in ["health", "HEALTH", "get_draft", "GET_DRAFT"] {
        assert!(!rules.contains(left_out), "{left_out}: {rules}");
    }

    Ok(())
}

#[test]
fn a_result_has_a_variant_for_each_success_its_handler_answers() -> TestResult {
    let (operations, _) = printed_operations(&contract_with_every_form()?)?;

    for (start, expected) in [
        (
            "pub struct CreateTaskResponse201 {",
            "\n    pub body: schemas::Task,\n    pub location: String,\n    pub x_rank: Option<i64>,\n    \
             pub x_first: Option<bool>,",
        ),
        (
            "pub enum GetPreferencesResult {",
            "\n    Status200(GetPreferencesResponse200),",
        ),
        (
            "pub struct ListTasksResponse200 {",
            "\n    pub body: Vec<schemas::Task>,",
        ),
        (
            "pub enum PurgeTaskResult {",
            "\n    Status204(PurgeTaskResponse204),",
        ),
    ] {
        assert_eq!(item(&operations, start)?, expected, "{start}");
    }

    assert!(operations.contains("impl From<schemas::Task> for UpdateTaskResult {"));
    assert!(!operations.contains(" for CreateTaskResult {"));
    assert!(!operations.contains(" for PurgeTaskResult {"));

    Ok(())
}

#[test]
fn an_answer_no_module_writes_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;

        let creation = json_at_mut(operation_mut(document, "createTask")?, "/responses/0")?;

        creation["media"] = json!("text/csv");
        creation["headers"] = json!([{
            "name": "X-Ratio",
            "type": { "kind": "scalar", "type": "number", "refinements": {} },
            "required": true,
        }]);

        Ok(())
    })?;
    let (_, refusals) = printed_operations(&ir)?;
    let found: Vec<(&str, &str)> = refusals
        .iter()
        .map(|refusal| {
            (
                refusal.operation.as_ref().map_or("", |id| id.as_str()),
                refusal.code.as_str(),
            )
        })
        .collect();

    assert_eq!(
        found,
        [
            ("createTask", "response.media.unsupported"),
            ("createTask", "response.header.type.unsupported"),
            ("listChannels", "response.shape.unsupported"),
            ("listTasks", "response.shape.unsupported"),
        ]
    );

    Ok(())
}

#[test]
fn a_header_the_server_writes_is_refused_by_name() -> TestResult {
    let header = |name: &str| {
        json!({
            "name": name,
            "type": { "kind": "scalar", "type": "string", "refinements": {} },
            "required": true,
        })
    };
    let ir = reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;
        answer_every_written_form(document)?;

        json_at_mut(operation_mut(document, "createTask")?, "/responses/0")?["headers"] = json!([
            header("content-TYPE"),
            header("Content-Length"),
            header("TRANSFER-ENCODING"),
            header("Connection"),
        ]);
        // Without a body, nothing else writes the media.
        json_at_mut(operation_mut(document, "purgeTask")?, "/responses/0")?["headers"] =
            json!([header("Content-Type")]);

        Ok(())
    })?;
    let operation = ir
        .operations
        .iter()
        .position(|operation| operation.id.as_str() == "createTask")
        .ok_or("no createTask")?;
    let (_, refusals) = printed_operations(&ir)?;
    let found: Vec<(String, Option<String>)> = refusals
        .into_iter()
        .map(|refusal| (refusal.code.as_str().to_owned(), refusal.member))
        .collect();
    let expected: Vec<(String, Option<String>)> = (0..4)
        .map(|index| {
            (
                "response.header.unsupported".to_owned(),
                Some(format!(
                    "/operations/{operation}/responses/0/headers/{index}"
                )),
            )
        })
        .collect();

    assert_eq!(found, expected);

    Ok(())
}

#[test]
fn an_error_no_module_can_describe_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;
        answer_every_written_form(document)?;

        // Only an IR of a later revision holds a nature this generator does not know.
        *json_at_mut(document, "/errors/api.rate_limited/nature")? = json!("zzz");

        for error in json_at_mut(operation_mut(document, "createTask")?, "/errors")?
            .as_array_mut()
            .ok_or("the errors are no list")?
        {
            if error["code"] == "api.not_found" {
                error["code"] = json!("api.gone");
            } else if error.get("retryHeader").is_some() {
                error["retryHeader"]["unit"] = json!("fortnight");
            }
        }

        Ok(())
    })?;
    let (_, refusals) = printed_operations(&ir)?;
    let found: Vec<(&str, &str)> = refusals
        .iter()
        .map(|refusal| {
            (
                refusal.code.as_str(),
                refusal.member.as_deref().unwrap_or_default(),
            )
        })
        .collect();

    assert_eq!(
        found,
        [
            ("ir.value.unknown", "/errors/api.rate_limited/nature"),
            ("error.code.undeclared", "/operations/2/errors/4"),
            (
                "ir.value.unknown",
                "/operations/2/errors/9/retryHeader/unit"
            ),
        ]
    );

    Ok(())
}

#[test]
fn a_nullable_body_with_proofs_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;

        // A `null` body would be accepted before its proofs are looked for.
        *json_at_mut(operation_mut(document, "purgeTask")?, "/input/schema")? =
            with_members(reference("CreateTask"), &json!({ "nullable": true }));

        Ok(())
    })?;
    let operation = ir
        .operations
        .iter()
        .position(|operation| operation.id.as_str() == "purgeTask")
        .ok_or("no purgeTask")?;
    let (_, refusals) = printed_validation(&ir)?;
    let refused: Vec<(String, Option<String>)> = refusals
        .into_iter()
        .map(|refusal| (refusal.code.as_str().to_owned(), refusal.member))
        .collect();

    assert_eq!(
        refused,
        [(
            "input.proofs.unsupported".to_owned(),
            Some(format!("/operations/{operation}/input/proofs"))
        )]
    );

    Ok(())
}

#[test]
fn a_signed_body_is_never_printed() -> TestResult {
    let ir = reference_ir_with("tasks", reject_stripped_fields)?;
    let (operations, _) = printed_operations(&ir)?;
    let debug = item(&operations, "impl ::std::fmt::Debug for PaymentsInput {")?;

    assert!(
        debug.contains(r#".field("body", &format_args!("[redacted]"))"#),
        "{debug}"
    );

    Ok(())
}

#[test]
fn an_input_member_removed_when_its_right_is_denied_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", answer_every_written_form)?;
    let operation = ir
        .operations
        .iter()
        .position(|operation| operation.id.as_str() == "updatePreferences")
        .ok_or("no updatePreferences")?;
    let (_, refusals) = printed_operations(&ir)?;
    let refused: Vec<(String, Option<String>)> = refusals
        .into_iter()
        .map(|refusal| (refusal.code.as_str().to_owned(), refusal.member))
        .collect();

    assert_eq!(
        refused,
        [(
            "fieldRight.inputPolicy.strip.unsupported".to_owned(),
            Some(format!("/operations/{operation}/fieldRights/0/inputPolicy"))
        )]
    );

    Ok(())
}

#[test]
fn a_sort_key_a_right_restricts_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;
        answer_every_written_form(document)?;

        let sort_key = json_at_mut(operation_mut(document, "listTasks")?, "/paging/sortKeys/0")?;

        sort_key["right"] = json!("tasks.seeEffort");
        sort_key["subject"] = json!({ "source": { "in": "query", "name": "state" } });

        Ok(())
    })?;
    let operation = ir
        .operations
        .iter()
        .position(|operation| operation.id.as_str() == "listTasks")
        .ok_or("no listTasks")?;
    let (_, refusals) = printed_operations(&ir)?;
    let refused: Vec<(&str, Option<&str>)> = refusals
        .iter()
        .map(|refusal| (refusal.code.as_str(), refusal.member.as_deref()))
        .collect();
    let right = format!("/operations/{operation}/paging/sortKeys/0/right");

    assert_eq!(
        refused,
        [("paging.sortKey.right.unsupported", Some(right.as_str()))]
    );

    Ok(())
}

#[test]
fn a_deprecated_declaration_says_so_after_its_docs() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let documented = json!({ "deprecated": true, "docs": { "summary": "The old name." } });
        let bare = json!({ "deprecated": true });
        let members = [
            property("documented", &text(), &documented),
            property("bare", &text(), &bare),
        ];

        add_object(document, "Old", &["old"], &members)?;
        json_at_mut(document, "/schemas/Old")?["deprecated"] = json!(true);

        Ok(())
    })?;
    let (schemas, _) = printed_schemas(&ir)?;
    let expected = "
    /// The old name.
    ///
    /// Deprecated.
    pub documented: String,
    /// Deprecated.
    pub bare: String,";

    assert_eq!(item(&schemas, "pub struct Old {")?, expected);
    assert!(
        schemas.contains("\n/// Deprecated.\n#[derive(Clone, Debug, PartialEq, "),
        "{schemas}"
    );

    Ok(())
}

#[test]
fn two_members_with_one_rust_name_are_refused() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let required = json!({});

        add_object(
            document,
            "Twice",
            &["twice"],
            &[
                property("dueAt", &text(), &required),
                property("due_at", &text(), &required),
            ],
        )
    })?;
    let (_, refusals) = printed_schemas(&ir)?;
    let codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    assert_eq!(codes, ["name.collision"]);

    Ok(())
}

#[test]
fn a_pattern_the_regex_crate_cannot_compile_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let looking_ahead = json!({
            "kind": "scalar",
            "type": "string",
            "refinements": { "pattern": { "normalized": "^(?=a)", "source": "^(?=a)" } },
        });
        let code = property("code", &looking_ahead, &json!({}));

        add_object(document, "Coded", &["coded"], &[code])
    })?;

    assert_eq!(
        refused_by_both_modules(&ir)?,
        [(
            "scalar.pattern.unsupported".to_owned(),
            "/schemas/Coded/properties/0/type/refinements/pattern".to_owned()
        )]
    );

    Ok(())
}

#[test]
fn a_union_tagged_by_a_header_is_refused_once_for_both_modules() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        add_object(document, "Waiting", &["waiting"], &[])?;
        add_schema(
            document,
            "Event",
            &["event"],
            &json!({
                "kind": "union",
                "tag": { "in": "header", "name": "X-Event" },
                "variants": [{ "tag": "waiting", "schema": "Waiting" }],
            }),
        )
    })?;

    assert_eq!(
        refused_by_both_modules(&ir)?,
        [(
            "schema.union.header.unsupported".to_owned(),
            "/schemas/Event/tag".to_owned()
        )]
    );

    Ok(())
}

#[test]
fn the_forms_no_app_needs_yet_are_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let wide = json!({
            "kind": "scalar", "type": "integer", "format": "int64", "refinements": {}
        });
        let defaulted = json!({ "optional": true, "default": "draft" });

        add_object(
            document,
            "Waiting",
            &["waiting"],
            &[
                property("size", &wide, &json!({})),
                property("state", &text(), &defaulted),
            ],
        )?;
        add_schema(
            document,
            "Labels",
            &["labels"],
            &json!({ "kind": "map", "values": text() }),
        )?;
        add_schema(
            document,
            "Event",
            &["event"],
            &json!({
                "kind": "union",
                "tag": { "in": "header", "name": "X-Event" },
                "variants": [{ "tag": "waiting", "schema": "Waiting" }],
            }),
        )
    })?;
    let (_, refusals) = printed_schemas(&ir)?;
    let mut codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    codes.sort_unstable();

    assert_eq!(
        codes,
        [
            "format.wide.unsupported",
            "member.default.unsupported",
            "schema.map.unsupported",
            "schema.union.header.unsupported",
        ]
    );

    Ok(())
}

#[test]
fn a_right_and_a_rule_of_one_name_have_two_hooks() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let mut rule = document["rules"]["throttle"].clone();

        rule["id"] = json!("roles");
        document["rules"]["roles"] = rule;
        operation_mut(document, "assignTask")?["requires"]
            .as_array_mut()
            .ok_or("no requires")?
            .push(json!({ "kind": "rule", "rule": "roles", "bucket": "write" }));

        Ok(())
    })?;
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let hooks = rust_names(&ir, &mut refusals)?.hooks;

    assert_eq!(refusals.into_refusals(), []);
    assert_eq!(hooks.hooks_trait.as_deref(), Some("TasksHooks"));
    assert_eq!(hooks.rights["roles"].method, "decide_right_roles");
    assert_eq!(hooks.rights["roles"].denial, "RightRolesDenial");
    assert_eq!(hooks.rules["roles"].method, "decide_rule_roles");
    assert_eq!(hooks.rules["roles"].denial, "RuleRolesDenial");
    assert_eq!(hooks.identities["user"].request, "AuthenticateUser");
    // The identity names no code: the api's own denies.
    assert_eq!(
        hooks.identities["user"].denial_variants["api.unauthenticated"],
        "ApiUnauthenticated"
    );
    assert_eq!(hooks.scope_values["channel"].type_name, "ChannelScope");
    // No operation of this contract calls it.
    assert!(!hooks.identities.contains_key("service"));

    Ok(())
}

#[test]
fn a_right_s_hook_takes_the_words_of_its_code_name() -> TestResult {
    // A right whose name yields no word, one whose code name replaces it, and two names of one
    // spelling that a code name keeps apart.
    let rights = [
        ("*", Some(["everything"].as_slice())),
        ("weird.right", Some(["nice", "right"].as_slice())),
        ("tasks.change", None),
        ("tasks_change", Some(["change", "any", "task"].as_slice())),
    ];
    let ir = reference_ir_with("tasks", |document| {
        for (id, code_name) in rights {
            let added = code_name.map_or_else(
                || json!({}),
                |segments| json!({ "codeName": { "role": "member", "segments": segments } }),
            );

            add_declaration(document, "/rights", "tasks.update", id, &added)?;
            push(
                operation_mut(document, "getTask")?,
                "/requires",
                json!({ "kind": "right", "right": id }),
            )?;
        }

        Ok(())
    })?;
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let hooks = rust_names(&ir, &mut refusals)?.hooks;
    let names_of = |id: &str| {
        let right = &hooks.rights[id];

        (
            right.method.as_str(),
            right.request.as_str(),
            right.denial.as_str(),
        )
    };

    assert_eq!(refusals.into_refusals(), []);
    assert_eq!(
        names_of("*"),
        (
            "decide_right_everything",
            "DecideRightEverything",
            "RightEverythingDenial"
        )
    );
    assert_eq!(
        names_of("weird.right"),
        (
            "decide_right_nice_right",
            "DecideRightNiceRight",
            "RightNiceRightDenial"
        )
    );
    assert_eq!(names_of("tasks.change").0, "decide_right_tasks_change");
    assert_eq!(names_of("tasks_change").0, "decide_right_change_any_task");

    Ok(())
}

/// Removes the unauthenticated error of every operation, as when each takes a guest.
fn drop_unauthenticated_errors(document: &mut Value) -> TestResult {
    let operations = json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or("no operations")?;

    for operation in operations {
        operation["errors"]
            .as_array_mut()
            .ok_or("no errors")?
            .retain(|error| error["code"] != "api.unauthenticated");
    }

    Ok(())
}

#[test]
fn an_identity_without_errors_denies_with_the_api_s_unauthenticated_error() -> TestResult {
    let by_default = reference_ir_with("tasks", drop_unauthenticated_errors)?;
    // The api answers another code: an operation of another identity is the only one that says which.
    let bound_by_the_api = reference_ir_with("tasks", |document| {
        drop_unauthenticated_errors(document)?;
        push(
            operation_mut(document, "payments")?,
            "/errors",
            json!({
                "code": "state.conflict",
                "origin": { "layer": "api", "pointer": "/errors" },
                "roles": [{ "role": "unauthenticated" }],
            }),
        )
    })?;

    for (ir, code, variant) in [
        (by_default, "api.unauthenticated", "ApiUnauthenticated"),
        (bound_by_the_api, "state.conflict", "StateConflict"),
    ] {
        let mut refusals = Refusals::new(TargetId::new("axum"));
        let hooks = rust_names(&ir, &mut refusals)?.hooks;
        let (module, module_refusals) = printed_hooks(&ir)?;
        let variants: Vec<(&str, &str)> = hooks.identities["user"]
            .denial_variants
            .iter()
            .map(|(code, variant)| (code.as_str(), variant.as_str()))
            .collect();

        assert_eq!(refusals.into_refusals(), [], "{code}");
        assert_eq!(module_refusals, [], "{code}");
        assert_eq!(variants, [(code, variant)]);
        assert!(module.contains(&format!("    {variant},\n")), "{module}");
    }

    let undeclared = refused_hooks(|document| {
        drop_unauthenticated_errors(document)?;
        json_at_mut(document, "/errors")?
            .as_object_mut()
            .ok_or("no errors")?
            .remove("api.unauthenticated");

        Ok(())
    })?;

    // Neither identity the api uses lists an error of its own.
    assert_eq!(
        undeclared,
        [
            refusal("error.code.undeclared", "/identities/stripe/errors"),
            refusal("error.code.undeclared", "/identities/user/errors"),
        ]
        .concat()
    );

    Ok(())
}

/// The code and the place of each refusal of the hooks of the reference contract, once `change` is made.
fn refused_hooks(
    change: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<Vec<(String, String)>> {
    let (_, refusals) = printed_hooks(&reference_ir_with("tasks", change)?)?;

    Ok(refusals
        .into_iter()
        .map(|refusal| {
            (
                refusal.code.as_str().to_owned(),
                refusal.member.unwrap_or_default(),
            )
        })
        .collect())
}

fn refusal(code: &str, member: &str) -> Vec<(String, String)> {
    vec![(code.to_owned(), member.to_owned())]
}

#[test]
fn a_hook_no_module_writes_is_refused_by_name() -> TestResult {
    let two_principals = refused_hooks(|document| {
        push(
            operation_mut(document, "payments")?,
            "/requires",
            json!({ "kind": "right", "right": "preferences.digest" }),
        )
    })?;
    let variants = refused_hooks(|document| {
        *json_at_mut(document, "/identities/stripe/principal")? =
            json!({ "kind": "variants", "discriminator": "kind", "variants": {} });

        Ok(())
    })?;
    let two_delays = refused_hooks(|document| {
        let throttle = json_at_mut(operation_mut(document, "createTask")?, "/requires/0")?.clone();
        let limited = json!({
            "code": "api.rate_limited",
            "origin": { "layer": "api", "pointer": "/errors" },
        });
        let archive = operation_mut(document, "archiveTask")?;

        push(archive, "/requires", throttle)?;
        push(archive, "/errors", limited)
    })?;
    let other_scope = refused_hooks(|document| {
        let requirement = json_at_mut(operation_mut(document, "searchTasks")?, "/requires/0")?;

        *json_at_mut(requirement, "/subject/source")? =
            json!({ "in": "query", "name": "channelId" });

        Ok(())
    })?;

    assert_eq!(
        two_principals,
        refusal("right.principals.unsupported", "/rights/preferences.digest")
    );
    assert_eq!(
        variants,
        refusal(
            "principal.variants.unsupported",
            "/identities/stripe/principal"
        )
    );
    assert_eq!(
        two_delays,
        refusal("denial.retryHeader.unsupported", "/rules/throttle/errors")
    );
    assert_eq!(
        other_scope,
        refusal(
            "right.subject.source.unsupported",
            "/operations/14/requires/0/subject/source"
        )
    );

    Ok(())
}
