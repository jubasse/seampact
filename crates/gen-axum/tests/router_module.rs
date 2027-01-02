//! The router of the reference contracts' operations that are public or ask one identity, which a request may leave out,
//! some inside a scope: `rustfmt` leaves it as it is, clippy accepts it, and it serves requests (`compiled/served.rs`,
//! `compiled/guests.rs`, `compiled/guarded.rs`).
//! The other forms are refused by name.

use std::fs;
use std::path::{Path, PathBuf};

use seampact_family_rust::{UnknownPaths, rust_names};
use seampact_gen_axum::{AXUM, router_module};
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_plan::server_forms::Refusals;
use seampact_target::{
    ArtefactSet, GenerateRequest, Generated, Generator, Refusal, Refused, TargetFailure, TargetId,
};
use seampact_target_testing::{
    TestResult, add_object, add_paging_positions, assert_succeeds, cargo, cargo_doc, check_format,
    copy_rust_lock_file, json_at_mut, json_items_at_mut, operation_mut, property, reference,
    reference_ir, reference_ir_with, reject_stripped_fields, text, with_members,
};
use serde_json::{Value, json};

const RUST_WORKSPACE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rust");
const SERVED_TEST: &str = include_str!("compiled/served.rs");
const GUESTS_TEST: &str = include_str!("compiled/guests.rs");
const GUARDED_TEST: &str = include_str!("compiled/guarded.rs");
const GONE_CLIENT_MODULE: &str = include_str!("compiled/gone_client.rs");
const PAGED_TEST: &str = include_str!("compiled/paged.rs");
const STORE_MODULE: &str = include_str!("compiled/store.rs");
const CACHED_TEST: &str = include_str!("compiled/cached.rs");
/// Where the service serves its api, before the paths of the contract.
const MOUNT: &str = "/tasks-service";
const SERVED_OPERATIONS: [&str; 5] = [
    "health",
    "getDraft",
    "getPreferences",
    "payments",
    "listChannels",
];
/// Those inside a scope; all but the first ask a right or a rule, or the right of a member of a body.
const GUARDED_OPERATIONS: [&str; 8] = [
    "getChannel",
    "getTask",
    "assignTask",
    "purgeTask",
    "createTask",
    "updateTask",
    "getTasksBatch",
    "searchTasks",
];
/// Past the length at which each call that names an operation breaks.
/// The right of `listed_ir` that guests may have.
const OPEN_RIGHT: &str = "tasks.seeOpen";
const LONGEST_OPERATION_NAME: usize = 60;

/// A copy of `operation` under the name `id`.
fn renamed(operation: &Value, id: &str, method: &str, path: &str) -> TestResult<Value> {
    let mut copy = operation.clone();

    *json_at_mut(&mut copy, "/id")? = json!(id);
    *json_at_mut(&mut copy, "/name/segments")? = json!([id]);
    *json_at_mut(&mut copy, "/method")? = json!(method);
    *json_at_mut(&mut copy, "/path")? = json!(path);

    Ok(copy)
}

/// The operations of `document`.
fn operations_of(document: &mut Value) -> TestResult<&mut Vec<Value>> {
    json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or_else(|| "the operations are no list".into())
}

fn has_id(operation: &Value, id: &str) -> bool {
    operation.get("id").is_some_and(|value| value == id)
}

/// A copy of the operation `id` of `operations`.
fn operation_named(operations: &[Value], id: &str) -> TestResult<Value> {
    operations
        .iter()
        .find(|operation| has_id(operation, id))
        .cloned()
        .ok_or_else(|| format!("no operation {id}").into())
}

/// Makes the list `id` clamp its limit, with a default and a maximum small enough to send more than.
fn clamp_pages(operations: &mut [Value], id: &str) -> TestResult {
    let list = operations
        .iter_mut()
        .find(|operation| has_id(operation, id))
        .ok_or_else(|| format!("no operation {id}"))?;

    *json_at_mut(list, "/paging/defaultLimit")? = json!(2);
    *json_at_mut(list, "/paging/maxLimit")? = json!(3);
    *json_at_mut(list, "/paging/overLimit")? = json!("clamp");

    // The compiler writes no maximum on the parameter of a clamped limit.
    let limit = json_at_mut(list, "/params/query")?
        .as_array_mut()
        .into_iter()
        .flatten()
        .find(|param| param["name"] == "limit")
        .ok_or("no limit")?;

    if let Some(refinements) = json_at_mut(limit, "/type/refinements")?.as_object_mut() {
        refinements.remove("maximum");
    }

    Ok(())
}

/// The paging contract with a style of each position, `listCapped` clamped and the offset of `listEvents` a number.
fn positions_ir() -> TestResult<ContractIr> {
    reference_ir_with("tasksPaging", |document| {
        add_paging_positions(document)?;

        let events = operation_mut(document, "listEvents")?;
        let offset = json_at_mut(events, "/params/query/0/type")?;

        *offset = json!({ "kind": "scalar", "type": "integer", "refinements": {} });

        *json_at_mut(events, "/params/query/0/wire/kind")? = json!("number");

        clamp_pages(operations_of(document)?, "listCapped")
    })
}

/// Adds to the list `list` of `operation` the item of that of `declared` whose `key` is `name`.
fn copy_item(
    operation: &mut Value,
    declared: &Value,
    (list, key, name): (&str, &str, &str),
) -> TestResult {
    let copied = declared
        .pointer(list)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|item| item[key] == name)
        .ok_or_else(|| format!("no {name}"))?
        .clone();

    json_items_at_mut(operation, list)?.push(copied);

    Ok(())
}

/// Gives `read` the cache of `cached`, whose `ETag` is that of the body, with the header that asks it and its 304.
fn add_tagged_cache(read: &mut Value, cached: &Value) -> TestResult {
    insert(read, "", "cache", cached["cache"].clone())?;

    copy_item(read, cached, ("/params/header", "name", "If-None-Match"))?;
    copy_item(read, cached, ("/responses/0/headers", "name", "ETag"))?;

    let not_modified = cached.pointer("/responses/1").ok_or("no 304")?.clone();

    json_items_at_mut(read, "/responses")?.push(not_modified);

    Ok(())
}

/// Makes `operation` write under the idempotency of `written`, with the header, the errors and the reply header that
/// `written` declares for it.
fn add_idempotency(operation: &mut Value, written: &Value) -> TestResult {
    let idempotency = written.get("idempotency").ok_or("no idempotency")?.clone();

    operation
        .as_object_mut()
        .ok_or("no operation")?
        .insert("idempotency".to_owned(), idempotency);

    for item in [
        ("/params/header", "name", "Idempotency-Key"),
        ("/errors", "code", "api.idempotency_in_progress"),
        ("/errors", "code", "api.idempotency_key_reused"),
        ("/responses/0/headers", "name", "Idempotency-Replayed"),
    ] {
        copy_item(operation, written, item)?;
    }

    Ok(())
}

/// Adds `find`, a copy of `listTasks` that writes under the idempotency of `createTask`, and two that a guest may call:
/// `browse`, and `explore`, which asks the right `tasks.seeOpen`.
fn add_listed_copies(operations: &mut Vec<Value>, create_task: &Value) -> TestResult {
    let list = operation_named(operations, "listTasks")?;
    let mut find = renamed(&list, "find", "post", "/v1/channels/{channelId}/tasks/find")?;

    *json_at_mut(&mut find, "/safe")? = json!(false);
    add_idempotency(&mut find, create_task)?;

    let mut browse = renamed(
        &list,
        "browse",
        "get",
        "/v1/channels/{channelId}/tasks/browse",
    )?;

    *json_at_mut(&mut browse, "/access")? = json!({
        "kind": "optional", "identity": "user", "onRefused": "reject", "reason": "Guests too.",
        "schemes": ["bearer"], "origin": { "layer": "api", "pointer": "" }
    });
    *json_at_mut(&mut browse, "/scopes")? = json!([]);

    let mut explore = renamed(
        &browse,
        "explore",
        "get",
        "/v1/channels/{channelId}/tasks/explore",
    )?;

    *json_at_mut(&mut explore, "/fieldRights/0/right")? = json!(OPEN_RIGHT);

    operations.extend([find, browse, explore]);

    Ok(())
}

/// Gives the reads of the tasks the cache of `preferences`, whose replies to guests any cache may keep.
fn cache_by_body(operations: &mut [Value], preferences: &Value) -> TestResult {
    for operation in operations.iter_mut().filter(|read| read["method"] == "get") {
        add_tagged_cache(operation, preferences)?;

        if operation
            .pointer("/access/kind")
            .is_some_and(|kind| kind == "optional")
        {
            *json_at_mut(operation, "/cache/anonymous")? = json!("public");
            json_items_at_mut(operation, "/cache/perCallerKind")?
                .push(json!({ "caller": "anonymous", "cacheControl": "public, max-age=60" }));
        }
    }

    Ok(())
}

/// `chart`, a copy of `get_task` which answers a table of tasks, the member `x/y` of each behind the right of `effort`.
fn chart_of(get_task: &Value) -> TestResult<Value> {
    let mut chart = renamed(
        get_task,
        "chart",
        "get",
        "/v1/channels/{channelId}/tasks/{taskId}/chart",
    )?;

    *json_at_mut(&mut chart, "/fieldRights/0/pointer")? = json!("/x~1y");
    *json_at_mut(&mut chart, "/responses/0/shape")? = json!("table");

    Ok(chart)
}

/// The list of tasks, `chart` and the copies of `add_listed_copies`, whose items keep the member `x/y` behind the right of
/// `effort`, or behind a copy of it that guests may have.
fn listed_ir() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;

        let right = json_at_mut(document, "/rights/tasks.seeEffort")?.clone();
        let open_right = json!({ "id": OPEN_RIGHT, "guest": "Guests see most of it." });

        insert(
            document,
            "/rights",
            OPEN_RIGHT,
            with_members(right, &open_right),
        )?;

        let properties = json_at_mut(document, "/schemas/Task/properties")?
            .as_array_mut()
            .ok_or("no properties")?;
        let mut guarded = properties
            .iter()
            .find(|property| property["name"] == "effort")
            .ok_or("no effort")?
            .clone();

        *json_at_mut(&mut guarded, "/name")? = json!("x/y");
        properties.push(guarded);

        let operations = operations_of(document)?;
        let create_task = operation_named(operations, "createTask")?;
        let get_task = operation_named(operations, "getTask")?;
        let preferences = operation_named(operations, "getPreferences")?;

        operations.retain(|operation| has_id(operation, "listTasks"));

        let list = operations.first_mut().ok_or("no listTasks")?;

        list.as_object_mut()
            .ok_or("no operation")?
            .remove("filteredBy");
        *json_at_mut(list, "/fieldRights/0/pointer")? = json!("/x~1y");

        add_listed_copies(operations, &create_task)?;
        operations.push(chart_of(&get_task)?);
        cache_by_body(operations, &preferences)
    })
}

/// The operations the router serves, and three more: `into` on the path of `getDraft` under another parameter name,
/// `clone` on that of `health`, and one with a long name.
fn served_ir() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        let operations = operations_of(document)?;

        operations.retain(|operation| {
            SERVED_OPERATIONS
                .iter()
                .any(|served| has_id(operation, served))
        });

        let health = operation_named(operations, "health")?;
        let get_draft = operation_named(operations, "getDraft")?;
        let mut into = renamed(&get_draft, "into", "put", "/v1/me/drafts/{draft}")?;
        let long_name = "l".repeat(LONGEST_OPERATION_NAME);

        *json_at_mut(&mut into, "/params/path/0/name")? = json!("draft");
        clamp_pages(operations, "listChannels")?;
        operations.push(into);
        operations.push(renamed(&health, "clone", "post", "/v1/health")?);
        operations.push(renamed(
            &get_draft,
            &long_name,
            "get",
            "/v1/me/drafts/{draftId}/copy",
        )?);

        Ok(())
    })
}

/// `getPreferences` alone, changed by `change`.
fn preferences_ir(change: impl FnOnce(&mut Value) -> TestResult) -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        let operations = operations_of(document)?;
        let mut preferences = operation_named(operations, "getPreferences")?;

        change(&mut preferences)?;
        *operations = vec![preferences];

        Ok(())
    })
}

/// The cached reads of `tasksResponses`, `updateNote`, without which the version tag of `getNote` is refused, and `rotate`, a copy of `keyNote` posted under the idempotency of
/// `saveNote`, changed by `change`.
fn cached_ir(change: impl FnOnce(&mut Value) -> TestResult) -> TestResult<ContractIr> {
    reference_ir_with("tasksResponses", |document| {
        let operations = operations_of(document)?;
        let save_note = operation_named(operations, "saveNote")?;
        let mut rotate = renamed(
            &operation_named(operations, "keyNote")?,
            "rotate",
            "post",
            "/responses/v1/notes/{noteId}/key",
        )?;

        *json_at_mut(&mut rotate, "/safe")? = json!(false);
        add_idempotency(&mut rotate, &save_note)?;
        change(&mut rotate)?;
        operations.retain(|operation| {
            ["digest", "getNote", "keyNote", "updateNote"]
                .iter()
                .any(|kept| has_id(operation, kept))
        });
        operations.push(rotate);

        Ok(())
    })
}

/// Adds `wipe`, which asks the rule of `purgeTask` then the right of `assignTask`, and `amend`, which
/// asks the right of `updateTask` of the caller's own id, then that of `createTask` on `/title` after its own on
/// `/effort`.
fn add_requirement_copies(operations: &mut Vec<Value>) -> TestResult {
    let editor = json_at_mut(
        &mut operation_named(operations, "assignTask")?,
        "/requires/0",
    )?
    .clone();
    let mut purge = renamed(
        &operation_named(operations, "purgeTask")?,
        "wipe",
        "post",
        "/v1/channels/{channelId}/tasks/{taskId}/wipe",
    )?;
    let mut update = renamed(
        &operation_named(operations, "updateTask")?,
        "amend",
        "patch",
        "/v1/channels/{channelId}/tasks/{taskId}/amend",
    )?;

    if let Some(requires) = json_at_mut(&mut purge, "/requires")?.as_array_mut() {
        requires.push(editor);
    }

    *json_at_mut(&mut update, "/requires/0/subject/source")? =
        json!({ "in": "principal", "name": "userId" });

    let mut title_right = json_at_mut(
        &mut operation_named(operations, "createTask")?,
        "/fieldRights/0",
    )?
    .clone();

    *json_at_mut(&mut title_right, "/pointer")? = json!("/title");
    *json_at_mut(&mut title_right, "/schema")? = json!("UpdateTask");
    json_at_mut(&mut update, "/fieldRights")?
        .as_array_mut()
        .ok_or("no list")?
        .push(title_right);
    operations.extend([purge, update]);

    Ok(())
}

/// Adds two copies of `createTask` outside its scope, which ask only the right of `/effort` of the reply: `announce`, a public one, and one with a long
/// name whose caller may be a guest.
fn add_guest_copies(operations: &mut Vec<Value>) -> TestResult {
    let create_task = operation_named(operations, "createTask")?;
    let origin = json!({ "layer": "api", "pointer": "" });

    for (id, path, access) in [
        (
            "announce".to_owned(),
            "/v1/announcements",
            json!({ "kind": "public", "reason": "Guests too.", "origin": origin }),
        ),
        (
            "m".repeat(LONGEST_OPERATION_NAME),
            "/v1/suggestions",
            json!({
                "kind": "optional", "identity": "user", "onRefused": "reject", "reason": "Guests too.",
                "schemes": ["bearer"], "origin": origin
            }),
        ),
    ] {
        let mut copy = renamed(&create_task, &id, "post", path)?;

        *json_at_mut(&mut copy, "/access")? = access;

        for list in ["/params/path", "/scopes", "/requires"] {
            *json_at_mut(&mut copy, list)? = json!([]);
        }

        json_at_mut(&mut copy, "/fieldRights")?
            .as_array_mut()
            .ok_or("no list")?
            .retain(|right| right["direction"] == "output");

        operations.push(copy);
    }

    Ok(())
}

/// Adds `tally`, a copy of `assignTask` without its idempotency, whose bucket counts the task, the channel, a member the
/// caller may not have and the caller; `recount`, a copy of `tally` whose bucket counts a number of the path and the
/// task; and asks the bucket of `createTask` of the guests of `/v1/suggestions`.
fn add_counted_copies(document: &mut Value) -> TestResult {
    let tally_bucket = json!({
        "id": "tally",
        "key": [
            { "in": "path", "name": "taskId" },
            { "in": "scope", "name": "channel" },
            { "in": "principal", "name": "team" },
            { "in": "principal", "name": "userId" }
        ],
        "origin": { "layer": "shared", "pointer": "/buckets/tally" }
    });

    let pages_bucket = json!({
        "id": "pages",
        "key": [{ "in": "path", "name": "page" }, { "in": "path", "name": "taskId" }],
        "origin": { "layer": "shared", "pointer": "/buckets/pages" }
    });
    let buckets = json_at_mut(document, "/buckets")?
        .as_object_mut()
        .ok_or("no buckets")?;

    buckets.insert("tally".to_owned(), tally_bucket);
    buckets.insert("pages".to_owned(), pages_bucket);

    let members = json_at_mut(document, "/schemas/UserPrincipal/properties")?
        .as_array_mut()
        .ok_or("no properties")?;
    let mut team = members.first().ok_or("no property")?.clone();

    *json_at_mut(&mut team, "/name")? = json!("team");
    *json_at_mut(&mut team, "/optional")? = json!(true);
    *json_at_mut(&mut team, "/type")? =
        json!({ "kind": "scalar", "type": "string", "refinements": {} });
    members.push(team);

    let operations = operations_of(document)?;
    let mut create_task = operation_named(operations, "createTask")?;
    let throttle = json_at_mut(&mut create_task, "/requires/0")?.clone();
    let rate_limited = json_at_mut(&mut create_task, "/errors")?
        .as_array()
        .and_then(|errors| {
            errors
                .iter()
                .find(|error| error["code"] == "api.rate_limited")
        })
        .ok_or("no api.rate_limited")?
        .clone();
    let mut tally = renamed(
        &operation_named(operations, "assignTask")?,
        "tally",
        "post",
        "/v1/channels/{channelId}/tasks/{taskId}/tally",
    )?;

    *json_at_mut(&mut tally, "/requires")? = json!([throttle]);
    *json_at_mut(&mut tally, "/requires/0/bucket")? = json!("tally");
    json_at_mut(&mut tally, "/errors")?
        .as_array_mut()
        .ok_or("no errors")?
        .push(rate_limited);
    let mut recount = renamed(
        &tally,
        "recount",
        "post",
        "/v1/channels/{channelId}/tasks/{taskId}/pages/{page}/tally",
    )?;
    let path = json_at_mut(&mut recount, "/params/path")?
        .as_array_mut()
        .ok_or("no path")?;
    let mut page = path.first().ok_or("no parameter")?.clone();

    *json_at_mut(&mut page, "/name")? = json!("page");
    *json_at_mut(&mut page, "/type")? =
        json!({ "kind": "scalar", "type": "integer", "refinements": {} });
    path.push(page);
    *json_at_mut(&mut recount, "/requires/0/bucket")? = json!("pages");
    operations.extend([tally, recount]);

    for id in ["tally", "recount"] {
        exempt_from_idempotency(operations, id)?;
    }

    let suggest = operations
        .iter_mut()
        .find(|operation| operation["path"] == "/v1/suggestions")
        .ok_or("no suggestions")?;

    *json_at_mut(suggest, "/requires")? = json!([throttle]);

    Ok(())
}

/// Adds `import`, a copy of `createTask` whose body is a list of what `createTask` takes.
fn add_list_copy(operations: &mut Vec<Value>) -> TestResult {
    let mut import = renamed(
        &operation_named(operations, "createTask")?,
        "import",
        "post",
        "/v1/channels/{channelId}/tasks/import",
    )?;
    let body = json_at_mut(&mut import, "/input/schema")?;

    *body = json!({ "kind": "array", "items": body.clone() });
    operations.push(import);

    Ok(())
}

/// The IR document of the contract of the notes.
fn notes_document() -> TestResult<Value> {
    let mut notes = Value::Null;

    reference_ir_with("tasksResponses", |responses| {
        notes = responses.clone();

        Ok(())
    })?;

    Ok(notes)
}

/// Gives `getTask`, whose `effort` is behind a right, the cache of `preferences`, with the version of the task as its
/// `ETag`, as that of `getNote` is.
fn cache_by_version(document: &mut Value, preferences: &Value) -> TestResult {
    let get_note = operation_named(operations_of(&mut notes_document()?)?, "getNote")?;
    let get_task = operation_mut(document, "getTask")?;

    add_tagged_cache(get_task, preferences)?;
    json_items_at_mut(get_task, "/responses/0/headers")?.clear();

    copy_item(
        get_task,
        &get_note,
        ("/responses/0/headers", "name", "ETag"),
    )
}

/// Adds `revise`, a copy of `updateTask` whose version is in the `If-Match` header, as that of `updateNote` is, and which
/// is deprecated as `legacyNote` is, with the headers of its success; its successor is `updateTask`.
fn add_versioned_copy(document: &mut Value) -> TestResult {
    let mut notes = notes_document()?;
    let mut update_note = operation_named(operations_of(&mut notes)?, "updateNote")?;
    let operations = operations_of(document)?;
    let mut revise = renamed(
        &operation_named(operations, "updateTask")?,
        "revise",
        "patch",
        "/v1/channels/{channelId}/tasks/{taskId}/revise",
    )?;

    *json_at_mut(&mut revise, "/concurrency")? =
        json_at_mut(&mut update_note, "/concurrency")?.clone();

    *json_at_mut(&mut revise, "/concurrency/field")? = json!("version");

    let mut legacy_note = operation_named(operations_of(&mut notes)?, "legacyNote")?;
    let derived_headers = json_at_mut(&mut legacy_note, "/responses/0/headers")?
        .as_array()
        .ok_or("no list")?
        .clone();

    revise.as_object_mut().ok_or("no operation")?.insert(
        "deprecated".to_owned(),
        json_at_mut(&mut legacy_note, "/deprecated")?.clone(),
    );
    *json_at_mut(&mut revise, "/deprecated/successor/api")? = json!("tasks");
    *json_at_mut(&mut revise, "/deprecated/successor/id")? = json!("updateTask");
    json_at_mut(&mut revise, "/responses/0/headers")?
        .as_array_mut()
        .ok_or("no list")?
        .extend(derived_headers);

    for (list, key, names) in [
        ("/params/header", "name", &["If-Match"][..]),
        (
            "/errors",
            "code",
            &["api.precondition_failed", "api.precondition_required"],
        ),
    ] {
        let declared = update_note.pointer(list).and_then(Value::as_array);
        let copied = declared
            .into_iter()
            .flatten()
            .filter(|item| names.iter().any(|name| item[key] == *name))
            .cloned();

        json_at_mut(&mut revise, list)?
            .as_array_mut()
            .ok_or("no list")?
            .extend(copied);
    }

    operations.push(revise);

    let errors = json_at_mut(document, "/errors")?
        .as_object_mut()
        .ok_or("the errors are no object")?;

    for code in ["api.precondition_failed", "api.precondition_required"] {
        let error = json_at_mut(&mut notes, &format!("/errors/{code}"))?;

        errors.insert(code.to_owned(), error.clone());
    }

    Ok(())
}

/// Makes `field_right` ask `roles` of the channel for editors, a right that takes parameters.
fn ask_editors_of(field_right: &mut Value) -> TestResult {
    *json_at_mut(field_right, "/right")? = json!("roles");
    *json_at_mut(field_right, "/subject")? =
        json!({ "source": { "in": "scope", "name": "channel" } });
    field_right["params"] = json!({ "allowed": ["editor"] });

    Ok(())
}

/// Keeps `searchTasks` to the rights of its reply, and adds four copies of `getTasksBatch`: `review`, which answers a
/// list; `reveal`, which asks the right of `/taskId` before that of `/effort`; `gather`, which answers a list of boards
/// whose estimates may have no id, and asks another right; and `grade`, which asks a right with parameters.
fn add_reply_copies(document: &mut Value) -> TestResult {
    let mut see_estimate = json_at_mut(document, "/rights/tasks.seeEffort")?.clone();

    *json_at_mut(&mut see_estimate, "/id")? = json!("tasks.seeEstimate");
    json_at_mut(document, "/rights")?
        .as_object_mut()
        .ok_or("the rights are no object")?
        .insert("tasks.seeEstimate".to_owned(), see_estimate);

    let effort = json!({ "kind": "scalar", "type": "integer", "refinements": {} });
    let optional = json!({ "optional": true });

    add_object(
        document,
        "Estimate",
        &["estimate"],
        &[
            property("taskId", &text(), &optional),
            property("effort", &effort, &optional),
        ],
    )?;
    add_object(
        document,
        "TaskBoard",
        &["task", "board"],
        &[property(
            "estimates",
            &json!({ "kind": "array", "items": reference("Estimate") }),
            &json!({}),
        )],
    )?;

    let search = operation_mut(document, "searchTasks")?;

    *json_at_mut(search, "/requires")? = json!([]);
    search
        .as_object_mut()
        .ok_or("no operation")?
        .remove("budgetMs");

    let operations = operations_of(document)?;
    let batch = operation_named(operations, "getTasksBatch")?;

    for id in ["review", "reveal", "gather", "grade"] {
        let path = format!("/v1/channels/{{channelId}}/tasks/{id}");
        let mut copy = renamed(&batch, id, "post", &path)?;

        *json_at_mut(&mut copy, "/responses/0/shape")? = json!("list");

        let rights = json_at_mut(&mut copy, "/fieldRights")?;

        if id == "reveal" {
            let mut id_right = json_at_mut(rights, "/0")?.clone();

            *json_at_mut(&mut id_right, "/pointer")? = json!("/taskId");
            rights.as_array_mut().ok_or("no list")?.insert(0, id_right);
        }

        if id == "grade" {
            ask_editors_of(json_at_mut(rights, "/0")?)?;
        }

        if id == "gather" {
            let right = json_at_mut(rights, "/0")?;

            *json_at_mut(right, "/schema")? = json!("TaskBoard");
            *json_at_mut(right, "/pointer")? = json!("/estimates/*/effort");
            *json_at_mut(right, "/right")? = json!("tasks.seeEstimate");
            *json_at_mut(&mut copy, "/responses/0/body")? = reference("TaskBoard");
        }

        operations.push(copy);
    }

    Ok(())
}

/// Exempts the operation `id` from idempotency, so that its route claims no key.
fn exempt_from_idempotency(operations: &mut [Value], id: &str) -> TestResult {
    let exempted = operations
        .iter_mut()
        .find(|operation| has_id(operation, id))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| format!("no operation {id}"))?;

    exempted.insert(
        "idempotency".to_owned(),
        json!({
            "kind": "exempt",
            "reason": "Sending it twice is harmless.",
            "origin": { "layer": "api", "pointer": "" }
        }),
    );

    Ok(())
}

/// The operations inside a scope with the copies of `add_requirement_copies`, `add_guest_copies`,
/// `add_list_copy`, `add_versioned_copy`, `add_reply_copies` and `add_counted_copies`, `getTask` cached by
/// `cache_by_version`, and a copy of `getChannel` with a long name whose channel is inside a second scope, the workspace.
fn guarded_ir() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        let mut workspace = json_at_mut(document, "/scopes/channel")?.clone();

        *json_at_mut(&mut workspace, "/id")? = json!("workspace");

        if let Some(scopes) = json_at_mut(document, "/scopes")?.as_object_mut() {
            scopes.insert("workspace".to_owned(), workspace);
        }

        let operations = operations_of(document)?;
        let preferences = operation_named(operations, "getPreferences")?;

        operations.retain(|operation| {
            GUARDED_OPERATIONS
                .iter()
                .any(|guarded| has_id(operation, guarded))
        });

        add_requirement_copies(operations)?;
        add_guest_copies(operations)?;
        add_list_copy(operations)?;
        exempt_from_idempotency(operations, "purgeTask")?;

        let mut nested = renamed(
            &operation_named(operations, "getChannel")?,
            &"l".repeat(LONGEST_OPERATION_NAME),
            "get",
            "/v1/workspaces/{workspaceId}/channels/{channelId}",
        )?;

        for (list, name, value) in [
            ("/params/path", "/name", "workspaceId"),
            ("/scopes", "/scope", "workspace"),
        ] {
            let mut outer = json_at_mut(&mut nested, &format!("{list}/0"))?.clone();

            *json_at_mut(&mut outer, name)? = json!(value);

            if let Some(source) = outer.pointer_mut("/source/name") {
                *source = json!("workspaceId");
            }

            if let Some(items) = json_at_mut(&mut nested, list)?.as_array_mut() {
                items.insert(0, outer);
            }
        }

        operations.push(nested);

        add_versioned_copy(document)?;
        cache_by_version(document, &preferences)?;
        add_reply_copies(document)?;
        add_counted_copies(document)
    })
}

/// Adds `value` under `key` to the object at `pointer`.
fn insert(document: &mut Value, pointer: &str, key: &str, value: Value) -> TestResult {
    json_at_mut(document, pointer)?
        .as_object_mut()
        .ok_or_else(|| format!("{pointer} is no object"))?
        .insert(key.to_owned(), value);

    Ok(())
}

/// The api whose callers may be guests, with two operations that answer a tip: `tip`, for anyone, and `strictTip`, whose
/// guests bring no credential. Each asks a right for the secret of the tip, and one that guests may have for its hint.
fn welcome_ir() -> TestResult<ContractIr> {
    let mut right = Value::Null;
    let mut field_right = Value::Null;
    let mut forbidden = Value::Null;
    let mut forbidden_params = Value::Null;

    reference_ir_with("tasks", |tasks| {
        right = json_at_mut(tasks, "/rights/tasks.seeEffort")?.clone();
        forbidden = json_at_mut(tasks, "/errors/api.forbidden")?.clone();
        forbidden_params = json_at_mut(tasks, "/schemas/ApiForbiddenParams")?.clone();
        field_right = json_at_mut(operation_mut(tasks, "updateTask")?, "/fieldRights/0")?.clone();

        Ok(())
    })?;

    reference_ir_with("tasksOptionalAuth", |document| {
        let optional = json!({ "optional": true });

        add_object(
            document,
            "Tip",
            &["tip"],
            &[
                property("tipId", &text(), &json!({})),
                property("secret", &text(), &optional),
                property("hint", &text(), &optional),
            ],
        )?;
        insert(document, "/errors", "api.forbidden", forbidden)?;
        insert(document, "/schemas", "ApiForbiddenParams", forbidden_params)?;

        let mut field_rights = Vec::new();

        for (id, pointer, guest) in [
            ("secret", "/secret", None),
            ("hint", "/hint", Some("A hint is for everyone.")),
        ] {
            let mut declared = with_members(right.clone(), &json!({ "id": id }));

            if let Some(reason) = guest {
                declared = with_members(declared, &json!({ "guest": reason }));
            }

            insert(document, "/rights", id, declared)?;
            field_rights.push(with_members(
                field_right.clone(),
                &json!({
                    "right": id, "pointer": pointer, "schema": "Tip",
                    "subject": { "source": { "in": "holderField", "name": "tipId" } },
                }),
            ));
        }

        let operations = operations_of(document)?;
        let mut strict_tip = renamed(
            &operation_named(operations, "strictGreeting")?,
            "strictTip",
            "get",
            "/welcome/v1/strict-tip",
        )?;

        *json_at_mut(&mut strict_tip, "/name/segments")? = json!(["strict", "tip"]);
        *json_at_mut(&mut strict_tip, "/responses/0/body")? = reference("Tip");
        *json_at_mut(&mut strict_tip, "/fieldRights")? = json!(field_rights);

        let mut tip = renamed(&strict_tip, "tip", "get", "/welcome/v1/tip")?;

        *json_at_mut(&mut tip, "/params/header")? = json!([]);
        *json_at_mut(&mut tip, "/access")? = json!({
            "kind": "public", "reason": "Anyone may ask.", "origin": { "layer": "api", "pointer": "" }
        });
        json_items_at_mut(&mut tip, "/errors")?
            .retain(|error| error["code"] != "api.unauthenticated");
        operations.extend([strict_tip, tip]);

        Ok(())
    })
}

/// What the target generates for `ir`, served under `mount`.
fn generate(ir: &ContractIr, mount: &str, options: Option<&JsonValue>) -> TestResult<Generated> {
    let defaults = ArtefactSet::new(["bootCheck".to_owned(), "accessHooks".to_owned()]);
    let generated = Generator::generate(
        &AXUM,
        &GenerateRequest::new(ir)
            .with_options(options)
            .with_mount(Some(mount))
            .with_artefacts(&defaults),
    )?;

    Ok(generated)
}

/// Writes the files the target generates for `ir`, served under `mount`, in the directory `api`.
fn write_api(api: &Path, ir: &ContractIr, mount: &str, options: Option<&JsonValue>) -> TestResult {
    fs::create_dir_all(api)?;

    for file in generate(ir, mount, options)?.files {
        fs::write(api.join(file.path), file.contents)?;
    }

    Ok(())
}

/// Writes the crate that serves seven apis, under the lock file of the runtime crates.
fn served_crate() -> TestResult<PathBuf> {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("served-crate");

    let manifest = format!(
        "[package]\nname = \"served-api\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
         [dependencies]\naxum = {{ version = \"0.8\", default-features = false, features = [\"tokio\"] }}\n\
         seampact-axum = {{ path = \"{RUST_WORKSPACE}/seampact-axum\" }}\n\
         seampact-runtime = {{ path = \"{RUST_WORKSPACE}/seampact-runtime\" }}\n\
         serde = {{ version = \"1\", features = [\"derive\"] }}\nserde_json = \"1\"\n\n\
         [dev-dependencies]\ntokio = {{ version = \"1\", features = [\"macros\", \"rt\", \"sync\", \"time\"] }}\n\
         tower = {{ version = \"0.5\", features = [\"util\"] }}\n\n[workspace]\n"
    );

    write_api(&root.join("src/tasks"), &served_ir()?, MOUNT, None)?;
    write_api(&root.join("src/welcome"), &welcome_ir()?, "", None)?;
    let left_to_app = JsonValue::try_from(json!({ "catchAll": false }))?;

    write_api(
        &root.join("src/guarded"),
        &guarded_ir()?,
        "",
        Some(&left_to_app),
    )?;
    write_api(
        &root.join("src/paged"),
        &positions_ir()?,
        "",
        Some(&left_to_app),
    )?;
    write_api(
        &root.join("src/listed"),
        &listed_ir()?,
        "",
        Some(&left_to_app),
    )?;
    write_api(
        &root.join("src/preferences"),
        &preferences_ir(|_| Ok(()))?,
        "",
        Some(&left_to_app),
    )?;
    write_api(
        &root.join("src/responses"),
        &cached_ir(|_| Ok(()))?,
        "",
        Some(&left_to_app),
    )?;
    fs::create_dir_all(root.join("tests/gone_client"))?;
    fs::create_dir_all(root.join("tests/store"))?;
    fs::write(root.join("Cargo.toml"), manifest)?;
    copy_rust_lock_file(&root)?;
    fs::write(
        root.join("src/lib.rs"),
        "pub mod guarded;\npub mod listed;\npub mod paged;\npub mod preferences;\npub mod responses;\npub mod tasks;\npub mod welcome;\n",
    )?;
    fs::write(root.join("tests/served.rs"), SERVED_TEST)?;
    fs::write(root.join("tests/guests.rs"), GUESTS_TEST)?;
    fs::write(root.join("tests/guarded.rs"), GUARDED_TEST)?;
    fs::write(root.join("tests/paged.rs"), PAGED_TEST)?;
    fs::write(root.join("tests/cached.rs"), CACHED_TEST)?;
    fs::write(root.join("tests/gone_client/mod.rs"), GONE_CLIENT_MODULE)?;
    fs::write(root.join("tests/store/mod.rs"), STORE_MODULE)?;

    Ok(root)
}

#[test]
fn the_router_compiles_and_serves_requests() -> TestResult {
    let root = served_crate()?;

    assert_succeeds(
        "rustfmt --check",
        &check_format(
            &root,
            &[
                "src/tasks/mod.rs",
                "src/welcome/mod.rs",
                "src/guarded/mod.rs",
                "src/paged/mod.rs",
                "src/listed/mod.rs",
                "src/paged/router.rs",
                "src/listed/router.rs",
                "src/preferences/mod.rs",
                "src/preferences/router.rs",
                "src/preferences/contract.rs",
                "src/responses/mod.rs",
                "src/responses/router.rs",
                "src/responses/contract.rs",
                "src/tasks/router.rs",
                "src/welcome/router.rs",
                "src/guarded/router.rs",
                "src/guarded/contract.rs",
                "src/guarded/operations.rs",
                "src/guarded/validate.rs",
            ],
        )?,
    );
    assert_succeeds(
        "cargo clippy",
        &cargo(&root, &["clippy", "--all-targets", "--", "-D", "warnings"])?,
    );
    assert_succeeds("cargo doc", &cargo_doc(&root)?);
    assert_succeeds("cargo test", &cargo(&root, &["test"])?);

    Ok(())
}

/// What the router of `ir` refuses.
fn router_refusals(ir: &ContractIr) -> TestResult<Vec<Refusal>> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;

    router_module(
        ir,
        &names,
        MOUNT,
        UnknownPaths::AnsweredByApi,
        &mut refusals,
    );

    Ok(refusals.into_refusals())
}

/// The codes and members the router of `ir` refuses on `operation`.
fn refused_on(ir: &ContractIr, operation: &str) -> TestResult<Vec<(String, String)>> {
    Ok(router_refusals(ir)?
        .into_iter()
        .filter(|refusal| {
            refusal
                .operation
                .as_ref()
                .is_some_and(|id| id.as_str() == operation)
        })
        .map(|refusal| {
            (
                refusal.code.as_str().to_owned(),
                refusal.member.unwrap_or_default(),
            )
        })
        .collect())
}

#[test]
fn a_form_without_its_step_is_refused_by_name() -> TestResult {
    let ir = reference_ir("tasks")?;

    for (operation, expected) in [
        ("updateTask", &[] as &[&str]),
        ("createTask", &[]),
        ("listChannels", &[]),
        ("getDraft", &[]),
    ] {
        let codes: Vec<String> = refused_on(&ir, operation)?
            .into_iter()
            .map(|(code, _)| code)
            .collect();
        let expected: Vec<String> = expected
            .iter()
            .map(|form| format!("{form}.unsupported"))
            .collect();

        assert_eq!(codes, expected, "of {operation}");
    }

    Ok(())
}

#[test]
fn a_refusal_says_a_later_release_generates_the_form_and_names_none() -> TestResult {
    let messages: Vec<String> = router_refusals(&reference_ir("tasksAbsoluteUrls")?)?
        .into_iter()
        .map(|refusal| refusal.message)
        .collect();

    assert!(
        messages
            .iter()
            .any(|message| message.ends_with("yet: a later release of the target generates it.")),
        "{messages:?}"
    );
    assert!(
        !messages.iter().any(|message| message.contains("axum-")),
        "{messages:?}"
    );

    Ok(())
}

#[test]
fn a_contract_that_writes_absolute_urls_is_refused_at_the_api_level() -> TestResult {
    let refused: Vec<(String, String)> = router_refusals(&reference_ir("tasksAbsoluteUrls")?)?
        .into_iter()
        .filter(|refusal| refusal.operation.is_none())
        .map(|refusal| {
            (
                refusal.code.as_str().to_owned(),
                refusal.member.unwrap_or_default(),
            )
        })
        .collect();

    assert_eq!(
        refused,
        [(
            "urls.absolute.unsupported".to_owned(),
            "/api/wire/urls".to_owned()
        )]
    );

    Ok(())
}

#[test]
fn a_style_header_no_reply_can_carry_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasksPaging", |document| {
        add_paging_positions(document)?;

        *json_at_mut(document, "/pagings/cappedPages/response/headers")? = json!([
            { "name": "X I:", "value": { "kind": "slot", "slot": "total", "path": [] } },
            { "name": "X-Note", "value": { "kind": "literal", "value": "a\r\nb" } },
            { "name": "X-Tabbed", "value": { "kind": "literal", "value": "a\tb" } },
        ]);

        Ok(())
    })?;
    let refused: Vec<(String, String)> =
        match Generator::generate(&AXUM, &GenerateRequest::new(&ir).with_mount(Some(MOUNT))) {
            Err(TargetFailure::Refused(Refused(found))) => found
                .into_iter()
                .filter(|refusal| refusal.code.as_str().starts_with("paging.header."))
                .map(|refusal| {
                    (
                        refusal.code.as_str().to_owned(),
                        refusal.member.unwrap_or_default(),
                    )
                })
                .collect(),
            other => return Err(format!("not refused: {other:?}").into()),
        };

    assert_eq!(
        refused,
        [
            (
                "paging.header.name.unsupported".to_owned(),
                "/pagings/cappedPages/response/headers/0/name".to_owned()
            ),
            (
                "paging.header.value.unsupported".to_owned(),
                "/pagings/cappedPages/response/headers/1/value".to_owned()
            ),
        ]
    );

    Ok(())
}

#[test]
fn a_rule_proof_outside_the_body_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        *json_at_mut(document, "/rules/recentAuth/proof/in")? = json!("header");

        let operations = operations_of(document)?;
        let mut purge = operation_named(operations, "purgeTask")?;

        // The compiler puts a header proof among the headers, so the operation has no body.
        purge.as_object_mut().ok_or("no operation")?.remove("input");
        *operations = vec![purge];

        Ok(())
    })?;
    let codes: Vec<String> = router_refusals(&ir)?
        .into_iter()
        .map(|refusal| refusal.code.as_str().to_owned())
        .collect();

    assert_eq!(codes, ["rule.proof.placement.unsupported"]);

    Ok(())
}

/// The `hooks` module of the signed operation `payments`, whose signature scheme has `tolerance_ms`.
fn signed_hooks(tolerance_ms: u64) -> TestResult<String> {
    let ir = reference_ir_with("tasks", |document| {
        *json_at_mut(document, "/schemes/stripeSignature/signature/toleranceMs")? =
            json!(tolerance_ms);
        operations_of(document)?.retain(|operation| has_id(operation, "payments"));

        Ok(())
    })?;
    generated_file(&ir, "hooks.rs")
}

/// The contents of the file `name` the target generates for `ir`.
fn generated_file(ir: &ContractIr, name: &str) -> TestResult<String> {
    generate(ir, MOUNT, None)?
        .files
        .into_iter()
        .find(|file| file.path.as_str() == name)
        .map(|file| file.contents)
        .ok_or_else(|| format!("no {name}").into())
}

#[test]
fn the_hook_of_a_signed_identity_says_which_signature_the_app_checks() -> TestResult {
    for tolerance_ms in [300_000, 60_000] {
        let hooks = signed_hooks(tolerance_ms)?;
        let expected = format!(
            "the signature of header `stripe-signature`, encoded in hex, with a timestamp tolerance of {tolerance_ms} ms."
        );

        assert!(hooks.contains(&expected), "{hooks}");
    }

    Ok(())
}

/// The `tasks` contract whose only operation is `updateTask`, after `change`. Its first field right is on `/effort` of the
/// reply, its second on that of the request.
fn update_task_ir(change: impl FnOnce(&mut Value) -> TestResult) -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        let operations = operations_of(document)?;
        let mut update_task = operation_named(operations, "updateTask")?;

        change(&mut update_task)?;
        *operations = vec![update_task];

        Ok(())
    })
}

#[test]
fn the_parameters_of_a_right_on_a_member_of_a_reply_are_in_the_contract() -> TestResult {
    let ir = update_task_ir(|operation| ask_editors_of(json_at_mut(operation, "/fieldRights/0")?))?;
    let contract = generated_file(&ir, "contract.rs")?;

    assert!(
        contract.contains("UPDATE_TASK_FIELD_RIGHTS_0_PARAMS"),
        "{contract}"
    );

    Ok(())
}

#[test]
fn a_member_the_router_has_no_step_for_is_refused_by_name() -> TestResult {
    let origin = json!({ "layer": "api", "pointer": "" });
    let source = json!({ "in": "path", "name": "taskId" });

    for (member, value, form) in [
        (
            "principalRequires",
            json!([{ "field": "userId", "origin": origin }]),
            "principalRequires",
        ),
        (
            "bindings",
            json!([{ "from": source, "to": source, "origin": origin }]),
            "bindings",
        ),
        ("upstream", json!(["billing"]), "upstream"),
        ("features", json!(["search"]), "features"),
        (
            "degradable",
            json!({ "paths": ["/title"], "header": "X-Degraded", "origin": origin }),
            "degradable",
        ),
        ("filteredBy", json!("tasks.read"), "filteredBy"),
        ("budgetMs", json!(500), "deadline"),
        ("deadlineHeader", json!("X-Deadline"), "deadline"),
    ] {
        let ir = update_task_ir(|operation| {
            operation[member] = value;

            Ok(())
        })?;

        assert_eq!(
            refused_on(&ir, "updateTask")?,
            [(
                format!("{form}.unsupported"),
                format!("/operations/0/{member}")
            )],
            "{member}"
        );
    }

    Ok(())
}

#[test]
fn an_etag_on_an_operation_with_an_idempotency_key_is_refused_by_name() -> TestResult {
    let ir = cached_ir(|rotate| {
        *json_at_mut(rotate, "/cache/etag")? = json!(true);

        Ok(())
    })?;

    assert_eq!(
        refused_on(&ir, "rotate")?,
        [(
            "cache.etag.idempotency.unsupported".to_owned(),
            "/operations/4/cache/etag".to_owned()
        )]
    );

    Ok(())
}

#[test]
fn a_header_the_cache_writes_is_refused_when_the_handler_answers_it() -> TestResult {
    for name in ["ETag", "Cache-Control"] {
        // The derived `ETag` of the reply, turned into a header the handler answers.
        let ir = preferences_ir(|operation| {
            let header = json_at_mut(operation, "/responses/0/headers/0")?
                .as_object_mut()
                .ok_or("no header")?;

            header.remove("derivedFrom");
            header.insert("name".to_owned(), json!(name));

            Ok(())
        })?;
        let failure = match generate(&ir, MOUNT, None) {
            Ok(_) => return Err(format!("{name} is accepted").into()),
            Err(error) => error.downcast::<TargetFailure>()?,
        };
        let TargetFailure::Refused(Refused(found)) = *failure else {
            return Err(format!("{name} is not refused: {failure:?}").into());
        };
        let [refusal] = found.as_slice() else {
            return Err(format!("{name}: {found:?}").into());
        };

        assert_eq!(refusal.code.as_str(), "response.header.unsupported");
        assert!(
            refusal
                .message
                .contains(&format!("The response header '{name}', which the cache")),
            "{}",
            refusal.message
        );
    }

    Ok(())
}

#[test]
fn a_restricted_member_the_router_cannot_look_for_is_refused() -> TestResult {
    for (place, member, value, form) in [
        (1, "pointer", "/steps/*/effort", "fieldRight.pointer.items"),
        (0, "always", "absent", "fieldRight.always"),
    ] {
        let ir = update_task_ir(|operation| {
            json_at_mut(operation, &format!("/fieldRights/{place}"))?[member] = json!(value);

            Ok(())
        })?;

        assert_eq!(
            refused_on(&ir, "updateTask")?,
            [(
                format!("{form}.unsupported"),
                format!("/operations/0/fieldRights/{place}/{member}")
            )]
        );
    }

    Ok(())
}

#[test]
fn a_right_on_a_member_of_a_reply_asked_of_an_id_that_is_no_text_is_refused() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        *json_at_mut(document, "/rights/tasks.seeEffort/subject/idSchema")? =
            json!({ "kind": "scalar", "type": "integer", "refinements": {} });
        operations_of(document)?.retain(|operation| has_id(operation, "updateTask"));

        Ok(())
    })?;

    assert_eq!(
        refused_on(&ir, "updateTask")?,
        [(
            "fieldRight.subject.type.unsupported".to_owned(),
            "/operations/0/fieldRights/0/subject".to_owned()
        )]
    );

    Ok(())
}

#[test]
fn a_right_whose_subject_the_router_cannot_read_is_refused() -> TestResult {
    let refused = [(
        "right.subject.source.unsupported".to_owned(),
        "/operations/0/requires/0/subject/source/in".to_owned(),
    )];

    for (place, name) in [
        ("query", "taskId"),
        ("header", "X-Task"),
        ("body", "taskId"),
        ("holderField", "taskId"),
        ("principal", "nickname"),
        ("scope", "workspace"),
        ("path", "otherId"),
    ] {
        let ir = update_task_ir(|operation| {
            *json_at_mut(operation, "/requires/0/subject/source")? =
                json!({ "in": place, "name": name });

            Ok(())
        })?;

        assert_eq!(refused_on(&ir, "updateTask")?, refused, "from {place}");
    }

    let of_a_guest = update_task_ir(|operation| {
        *json_at_mut(operation, "/requires/0/subject/source")? =
            json!({ "in": "principal", "name": "userId" });
        *json_at_mut(operation, "/access")? = json!({ "kind": "optional", "identity": "user", "onRefused": "anonymous", "reason": "Guests too.", "schemes": ["bearer"],
                "origin": { "layer": "api", "pointer": "" } });

        Ok(())
    })?;

    assert_eq!(refused_on(&of_a_guest, "updateTask")?, refused);

    Ok(())
}

/// Where the reply of `updateTask` holds the union `Entry`.
#[derive(Clone, Copy)]
enum UnionPlace {
    Body,
    ItemOfAList,
}

/// What the other variant of `Entry` makes of `effort`, which `Task` restricts.
#[derive(Clone, Copy, Debug)]
enum OtherEffort {
    Unrestricted,
    Restricted,
    Absent,
}

/// `Task` under the name `OtherTask`, with `effort` as `other_effort` says.
fn other_task(task: &Value, other_effort: OtherEffort) -> TestResult<Value> {
    let mut other = task.clone();

    *json_at_mut(&mut other, "/id")? = json!("OtherTask");
    *json_at_mut(&mut other, "/name/segments")? = json!(["other", "task"]);

    let properties = json_at_mut(&mut other, "/properties")?
        .as_array_mut()
        .ok_or("no properties")?;
    let place = properties
        .iter()
        .position(|property| property.get("name").is_some_and(|name| name == "effort"))
        .ok_or("no effort")?;

    match other_effort {
        OtherEffort::Unrestricted => {
            properties
                .get_mut(place)
                .and_then(Value::as_object_mut)
                .ok_or("no effort")?
                .remove("restrictedTo");
        }
        OtherEffort::Restricted => {}
        OtherEffort::Absent => {
            properties.remove(place);
        }
    }

    Ok(other)
}

/// `updateTask` answering the union `Entry` of `Task` and `OtherTask`, itself or in the items of the list of `Board`,
/// after `edit`.
fn update_task_union_ir(
    place: UnionPlace,
    other_effort: OtherEffort,
    edit: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        let origin = json!({ "layer": "api", "pointer": "" });
        let other = other_task(json_at_mut(document, "/schemas/Task")?, other_effort)?;
        let entry = json!({ "id": "Entry", "kind": "union", "directions": ["output"], "docs": {},
            "examples": [], "extensions": {}, "name": { "role": "schema", "segments": ["entry"] },
            "origin": origin, "tag": { "in": "body", "property": "kind" },
            "variants": [{ "schema": "Task", "tag": "task" }, { "schema": "OtherTask", "tag": "other" }] });
        let entries = json!({ "name": "entries", "deprecated": false, "docs": {}, "extensions": {},
            "nullable": false, "optional": false, "sensitive": false, "origin": origin,
            "type": { "kind": "array", "items": { "kind": "ref", "schema": "Entry" }, "refinements": {} } });
        let board = json!({ "id": "Board", "kind": "object", "directions": ["output"], "docs": {},
            "examples": [], "extensions": {}, "name": { "role": "schema", "segments": ["board"] },
            "origin": origin, "properties": [entries] });
        let schemas = json_at_mut(document, "/schemas")?
            .as_object_mut()
            .ok_or("no schemas")?;

        schemas.insert("OtherTask".to_owned(), other);
        schemas.insert("Entry".to_owned(), entry);
        schemas.insert("Board".to_owned(), board);

        let operations = operations_of(document)?;
        let mut update_task = operation_named(operations, "updateTask")?;
        let (body, pointer) = match place {
            UnionPlace::Body => ("Entry", "/effort"),
            UnionPlace::ItemOfAList => ("Board", "/entries/*/effort"),
        };

        *json_at_mut(&mut update_task, "/responses/0/body/schema")? = json!(body);
        *json_at_mut(&mut update_task, "/fieldRights/0/schema")? = json!(body);
        *json_at_mut(&mut update_task, "/fieldRights/0/pointer")? = json!(pointer);
        *operations = vec![update_task];

        edit(document)
    })
}

#[test]
fn a_member_of_a_reply_that_another_variant_leaves_open_is_refused_by_name() -> TestResult {
    for (place, pointer) in [
        (UnionPlace::Body, "/effort"),
        (UnionPlace::ItemOfAList, "/entries/*/effort"),
    ] {
        let ir = update_task_union_ir(place, OtherEffort::Unrestricted, |_| Ok(()))?;
        let refusals: Vec<(String, String, String)> = router_refusals(&ir)?
            .into_iter()
            .filter(|refusal| refusal.operation.is_some())
            .map(|refusal| {
                (
                    refusal.code.as_str().to_owned(),
                    refusal.member.unwrap_or_default(),
                    refusal.message,
                )
            })
            .collect();

        assert_eq!(
            refusals,
            [(
                "fieldRight.union.unsupported".to_owned(),
                "/operations/0/fieldRights/0/pointer".to_owned(),
                format!(
                    "The route 'updateTask' asks a right for the member '{pointer}', which the variant 'OtherTask' of a union sends without that restriction: restrict it with the same right in both variants, or rename one of the two members."
                )
            )]
        );
    }

    Ok(())
}

#[test]
fn a_member_of_a_reply_that_no_variant_leaves_open_is_accepted() -> TestResult {
    for place in [UnionPlace::Body, UnionPlace::ItemOfAList] {
        for other_effort in [OtherEffort::Restricted, OtherEffort::Absent] {
            let ir = update_task_union_ir(place, other_effort, |_| Ok(()))?;

            assert_eq!(refused_on(&ir, "updateTask")?, [], "{other_effort:?}");
        }
    }

    Ok(())
}

/// The ids `updateTask` may ask its right of when it answers a task or another one without `effort`, each with the type
/// the hook is given: one the task always has, one it may lack, and one only the other has.
const UNION_SUBJECTS: [(&str, &str); 3] = [
    ("taskId", "&'request str"),
    ("ownerId", "Option<&'request str>"),
    ("noteId", "Option<&'request str>"),
];

#[test]
fn the_subject_of_a_right_is_optional_only_when_a_holder_of_its_member_may_lack_it() -> TestResult {
    for place in [UnionPlace::Body, UnionPlace::ItemOfAList] {
        for (subject, type_text) in UNION_SUBJECTS {
            let ir = update_task_union_ir(place, OtherEffort::Absent, |document| {
                json_items_at_mut(document, "/schemas/Task/properties")?.push(property(
                    "ownerId",
                    &text(),
                    &json!({ "optional": true }),
                ));
                *json_at_mut(document, "/schemas/OtherTask/properties")? =
                    json!([property("noteId", &text(), &json!({}))]);
                *json_at_mut(document, "/operations/0/fieldRights/0/subject/source/name")? =
                    json!(subject);

                Ok(())
            })?;
            let hooks = generated_file(&ir, "hooks.rs")?;
            let question = hooks
                .split("pub struct DecideRightTasksSeeEffort<")
                .nth(1)
                .and_then(|after| after.split("\n}").next())
                .ok_or("no question of the right")?;

            assert!(
                question.contains(&format!("pub subject_id: {type_text},")),
                "{subject}: {question}"
            );
        }
    }

    Ok(())
}

/// The codes and members refused on `createTask`, whose bucket counts `source`, after `change` of the contract.
fn refused_with_key(
    source: &Value,
    change: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<Vec<(String, String)>> {
    let ir = reference_ir_with("tasks", |document| {
        *json_at_mut(document, "/buckets/write/key/0")? = source.clone();
        change(document)?;

        operations_of(document)?.retain(|operation| has_id(operation, "createTask"));

        Ok(())
    })?;

    refused_on(&ir, "createTask")
}

#[test]
fn a_bucket_key_the_router_cannot_read_is_refused() -> TestResult {
    let refused = [(
        "bucket.key.unsupported".to_owned(),
        "/operations/0/requires/0/bucket".to_owned(),
    )];

    for (place, name) in [
        ("query", "title"),
        ("header", "X-Task"),
        ("body", "title"),
        ("holderField", "title"),
        ("address", "peer"),
        ("elsewhere", "title"),
        ("principal", "nickname"),
        ("scope", "workspace"),
        ("path", "taskId"),
    ] {
        let source = json!({ "in": place, "name": name });

        assert_eq!(
            refused_with_key(&source, |_| Ok(()))?,
            refused,
            "from {place}"
        );
    }

    let of_the_caller = json!({ "in": "principal", "name": "userId" });

    assert_eq!(refused_with_key(&of_the_caller, |_| Ok(()))?, []);

    let a_list = refused_with_key(&of_the_caller, |document| {
        let member = json_at_mut(document, "/schemas/UserPrincipal/properties/0/type")?;

        *member = json!({ "kind": "array", "items": member.clone() });

        Ok(())
    })?;

    assert_eq!(a_list, refused);

    Ok(())
}

#[test]
fn a_signature_a_request_may_leave_out_is_refused() -> TestResult {
    let ir = reference_ir_with("tasksOptionalAuth", |document| {
        *json_at_mut(document, "/operations/0/access/identity")? = json!("stripe");

        Ok(())
    })?;

    assert_eq!(
        refused_on(&ir, "greeting")?,
        [(
            "access.optional.signed.unsupported".to_owned(),
            "/operations/0/access".to_owned()
        )]
    );

    Ok(())
}

#[test]
fn a_segment_axum_reads_as_syntax_and_an_unknown_method_are_refused() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let operations = operations_of(document)?;

        for operation in operations {
            if has_id(operation, "getDraft") {
                *json_at_mut(operation, "/path")? = json!("/v1/:drafts/{draftId}");
            } else if has_id(operation, "health") {
                *json_at_mut(operation, "/method")? = json!("trace");
            }
        }

        Ok(())
    })?;

    assert_eq!(
        refused_on(&ir, "getDraft")?
            .into_iter()
            .map(|(code, _)| code)
            .collect::<Vec<_>>(),
        ["path.segment.literal.unsupported"]
    );

    let refused = refused_on(&ir, "health")?;

    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].1.ends_with("method"), "{refused:?}");

    Ok(())
}

#[test]
fn a_right_no_guest_is_asked_for_always_has_a_caller() -> TestResult {
    let hooks = generated_file(&welcome_ir()?, "hooks.rs")?;
    let question = hooks
        .split("pub struct DecideRightSecret<")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .ok_or("the hooks have no question for the right `secret`")?;

    assert!(question.contains("pub principal: &'request "), "{question}");

    Ok(())
}

#[test]
fn the_members_of_the_api_the_router_writes_nothing_of_are_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        *json_at_mut(document, "/api/wire/urls")? = json!("absolute");
        *json_at_mut(document, "/extensionKeys")? = json!({
            "rank": {
                "id": "rank",
                "prefix": "acme",
                "key": "rank",
                "schema": { "kind": "scalar", "type": "integer", "refinements": {} },
                "places": [],
                "origin": { "layer": "api", "pointer": "/x" },
            },
        });

        Ok(())
    })?;
    let codes: Vec<String> = router_refusals(&ir)?
        .into_iter()
        .filter(|refusal| refusal.operation.is_none())
        .map(|refusal| refusal.code.as_str().to_owned())
        .collect();

    assert_eq!(
        codes,
        ["urls.absolute.unsupported", "extensionKeys.unsupported"]
    );

    Ok(())
}

#[test]
fn a_principal_binding_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let draft = operation_mut(document, "getDraft")?;

        *json_at_mut(draft, "/bindings")? = json!([{
            "from": { "in": "path", "name": "id" },
            "to": { "in": "principal", "name": "profileId" },
            "origin": { "layer": "api", "pointer": "/bindings/0" },
        }]);

        Ok(())
    })?;

    assert_eq!(
        refused_on(&ir, "getDraft")?,
        [(
            "bindings.unsupported".to_owned(),
            "/operations/5/bindings".to_owned()
        )]
    );

    Ok(())
}
