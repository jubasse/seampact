//! The reference contract with every form `operations.go` calls, for the tests of the crates that write it.

use seampact_ir::ContractIr;
use seampact_target_testing::{
    TestResult, add_object, add_schema, answer_every_written_form, json_at_mut, json_items_at_mut,
    operation_mut, property, reference, reference_ir_with, reject_stripped_fields, text,
    with_members,
};
use serde_json::{Value, json};

pub(crate) fn param(name: &str, type_use: &Value, required: bool) -> Value {
    json!({ "name": name, "type": type_use, "required": required })
}

pub(crate) fn scalar(kind: &str) -> Value {
    json!({ "kind": "scalar", "type": kind, "refinements": {} })
}

/// Adds a rule's proof to the body of the operation `id`.
fn add_proof(document: &mut Value, id: &str) -> TestResult {
    let input = json_at_mut(operation_mut(document, id)?, "/input")?;
    let token = with_members(
        text(),
        &json!({ "refinements": { "minLength": 1, "maxLength": 512 }, "sensitive": true }),
    );
    let proof = json!({
        "name": "reauthToken",
        "schema": token,
        "derivedFrom": { "derivation": "rule.proof", "from": [] },
    });

    *input = with_members(input.clone(), &json!({ "proofs": [proof] }));

    Ok(())
}

/// Makes the body of an operation a union, sent with a proof beside its tag.
fn add_proof_beside_a_union(document: &mut Value) -> TestResult {
    let union = json!({
        "kind": "union",
        "tag": { "in": "body", "property": "kind" },
        "variants": [
            { "tag": "archive", "schema": "ArchiveTask" },
            { "tag": "assign", "schema": "AssignTaskInput" },
        ],
    });

    add_schema(document, "Archival", &["archival"], &union)?;
    json_at_mut(operation_mut(document, "archiveTask")?, "/input")?["schema"] =
        reference("Archival");

    add_proof(document, "archiveTask")
}

/// Declares the error `code`: the one of a refused access, with `added`.
pub(crate) fn add_error(document: &mut Value, code: &str, added: &Value) -> TestResult {
    let forbidden = json_at_mut(document, "/errors/api.forbidden")?.clone();
    let declaration = with_members(with_members(forbidden, &json!({ "code": code })), added);

    json_at_mut(document, "/errors")?
        .as_object_mut()
        .ok_or("the errors are no object")?
        .insert(code.to_owned(), declaration);

    Ok(())
}

/// Makes the caller of the operation `id` optional, with `on_refused` for a credential its hook refuses.
pub(crate) fn open_to_guests(document: &mut Value, id: &str, on_refused: &str) -> TestResult {
    let access = json_at_mut(operation_mut(document, id)?, "/access")?;

    *access = with_members(
        access.clone(),
        &json!({ "kind": "optional", "reason": "Anyone may look.", "onRefused": on_refused }),
    );

    Ok(())
}

/// Makes the operation `id` refuse a credential with a code that the other operations of its identity do not declare.
fn refuse_a_credential_with_another_code(document: &mut Value, id: &str) -> TestResult {
    const CODE: &str = "session.expired";

    for error in json_items_at_mut(operation_mut(document, id)?, "/errors")? {
        if error["code"] == "api.unauthenticated" {
            error["code"] = json!(CODE);
        }
    }

    add_error(document, CODE, &json!({ "http": { "status": 401 } }))
}

/// Gives the webhook's principal a union one of whose variants holds its tag alone.
fn add_empty_variant_to_a_principal(document: &mut Value) -> TestResult {
    let union = json!({
        "kind": "union",
        "tag": { "in": "body", "property": "kind" },
        "variants": [
            { "tag": "visitor", "schema": "Visitor" },
            { "tag": "key", "schema": "Key" },
        ],
    });

    add_object(document, "Visitor", &["visitor"], &[])?;
    add_schema(document, "CallerKind", &["caller", "kind"], &union)?;
    json_items_at_mut(document, "/schemas/WebhookCaller/properties")?.push(property(
        "kind",
        &reference("CallerKind"),
        &json!({}),
    ));

    Ok(())
}

/// Makes the operation `id` read the version it writes from in `If-Match`, with the codes of a version that is missing
/// or stale.
fn add_header_version(document: &mut Value, id: &str) -> TestResult {
    let codes = [
        ("api.precondition_required", 428, "preconditionRequired"),
        ("api.precondition_failed", 412, "preconditionFailed"),
    ];

    for (code, status, role) in codes {
        add_error(
            document,
            code,
            &json!({ "http": { "status": status }, "default": role }),
        )?;
        json_items_at_mut(operation_mut(document, id)?, "/errors")?.push(json!({
            "code": code,
            "origin": { "layer": "api", "pointer": "/errors" },
        }));
    }

    let operation = operation_mut(document, id)?;
    let derived_from = json!({ "derivation": "concurrency.version", "from": [] });

    *operation = with_members(
        operation.clone(),
        &json!({ "concurrency": {
            "version": { "in": "header", "name": "If-Match" },
            "field": "version",
            "derivedFrom": derived_from,
        } }),
    );
    json_items_at_mut(operation, "/params/header")?.push(with_members(
        param("If-Match", &text(), true),
        &json!({ "derivedFrom": derived_from }),
    ));

    Ok(())
}

/// Lowers a limit above the largest one of the list `id`, whose parameter then has no maximum.
fn clamp_the_limit(document: &mut Value, id: &str) -> TestResult {
    let list = operation_mut(document, id)?;

    *json_at_mut(list, "/paging/overLimit")? = json!("clamp");

    for param in json_items_at_mut(list, "/params/query")? {
        if param["name"] == "limit" {
            *json_at_mut(param, "/type/refinements")? = json!({ "minimum": "1" });
        }
    }

    Ok(())
}

/// Accepts null for the member `name` of `schema`.
fn accept_null(document: &mut Value, schema: &str, name: &str) -> TestResult {
    for property in json_items_at_mut(document, &format!("/schemas/{schema}/properties"))? {
        if property["name"] == name {
            json_at_mut(property, "/type")?["nullable"] = json!(true);
        }
    }

    Ok(())
}

/// Adds `importTasks`, a copy of `createTask` whose body is a list of what `createTask` takes.
fn import_tasks(document: &mut Value) -> TestResult {
    let mut import = operation_mut(document, "createTask")?.clone();
    let body = json_at_mut(&mut import, "/input/schema")?;

    *body = json!({ "kind": "array", "items": body.clone() });
    *json_at_mut(&mut import, "/id")? = json!("importTasks");
    *json_at_mut(&mut import, "/name/segments")? = json!(["import", "tasks"]);
    *json_at_mut(&mut import, "/path")? = json!("/v1/channels/{channelId}/tasks/import");
    json_items_at_mut(document, "/operations")?.push(import);

    Ok(())
}

/// Adds `discardDraft`, a copy of `deleteDraft` for anyone, who may send no idempotency key.
fn discard_a_draft_as_anyone(document: &mut Value) -> TestResult {
    let mut discard = operation_mut(document, "deleteDraft")?.clone();

    *json_at_mut(&mut discard, "/id")? = json!("discardDraft");
    *json_at_mut(&mut discard, "/name/segments")? = json!(["discard", "draft"]);
    *json_at_mut(&mut discard, "/path")? = json!("/v1/drafts/{draftId}");
    *json_at_mut(&mut discard, "/access")? = json!({
        "kind": "public",
        "reason": "The link to the draft is the secret.",
        "origin": { "layer": "api", "pointer": "/access" },
    });
    *json_at_mut(&mut discard, "/csrf")? = Value::Null;
    *json_at_mut(&mut discard, "/idempotency/required")? = json!(false);

    let headers = json_items_at_mut(&mut discard, "/params/header")?;

    headers.retain(|header| header["name"] == "Idempotency-Key");

    for header in headers {
        header["required"] = json!(false);
    }

    json_items_at_mut(&mut discard, "/errors")?.retain(|error| {
        error["code"] != "api.unauthenticated" && error["code"] != "api.csrf_invalid"
    });
    json_items_at_mut(document, "/operations")?.push(discard);

    Ok(())
}

/// Gives each access a cache whose headers depend on it: a directive for both kinds of caller, for one of them, and
/// `no-store` whatever the directives hold. A reply with a restricted member gets an `ETag`. The handler of one may answer a `Vary` of its own.
fn cache_for_each_caller(document: &mut Value) -> TestResult {
    const ANONYMOUS: &str = "public, max-age=60";
    const IDENTIFIED: &str = "private, max-age=60";

    let reference = json_at_mut(operation_mut(document, "getPreferences")?, "/cache")?.clone();
    let anonymous = json!({ "caller": "anonymous", "cacheControl": ANONYMOUS });
    let identified = json!({ "caller": "identified", "cacheControl": IDENTIFIED });

    for (id, changes) in [
        (
            "getPreferences",
            json!({ "perCallerKind": [anonymous, identified] }),
        ),
        (
            "getChannel",
            json!({ "perCallerKind": [anonymous], "etag": false }),
        ),
        (
            "listChannels",
            json!({ "perCallerKind": [identified], "etag": false }),
        ),
        ("getDraft", json!({ "vary": [], "etag": false })),
        (
            "health",
            json!({ "perCallerKind": [anonymous], "vary": [], "etag": false }),
        ),
        (
            "createTask",
            json!({ "noStore": true, "vary": [], "etag": false }),
        ),
        (
            "getTask",
            json!({ "perCallerKind": [], "vary": [], "etag": true }),
        ),
    ] {
        operation_mut(document, id)?["cache"] = with_members(reference.clone(), &changes);
    }

    json_items_at_mut(
        operation_mut(document, "getChannel")?,
        "/responses/0/headers",
    )?
    .push(json!({ "name": "Vary", "type": text(), "required": false }));

    Ok(())
}

/// Adds `reviseTask` and `readTask`, copies of `updateTask` and `getTask` whose version is in the headers `If-Match` and
/// `ETag`. Both are deprecated as `legacyNote` is, each for the operation it copies; the read is cached with an `ETag`.
pub(crate) fn add_versioned_copies(document: &mut Value) -> TestResult {
    let mut legacy_note = Value::Null;
    let mut concurrency = Value::Null;

    reference_ir_with("tasksResponses", |responses| {
        legacy_note = operation_mut(responses, "legacyNote")?.clone();
        concurrency = operation_mut(responses, "updateNote")?["concurrency"].clone();

        Ok(())
    })?;

    *json_at_mut(&mut concurrency, "/field")? = json!("version");

    for (id, copied, last_segment) in [
        ("reviseTask", "updateTask", "revise"),
        ("readTask", "getTask", "read"),
    ] {
        let mut copy = operation_mut(document, copied)?.clone();
        let mut deprecated = json_at_mut(&mut legacy_note, "/deprecated")?.clone();

        *json_at_mut(&mut deprecated, "/successor/api")? = json!("tasks");
        *json_at_mut(&mut deprecated, "/successor/id")? = json!(copied);
        *json_at_mut(&mut copy, "/id")? = json!(id);
        *json_at_mut(&mut copy, "/name/segments")? = json!([last_segment, "task"]);
        *json_at_mut(&mut copy, "/path")? = json!(format!(
            "/v1/channels/{{channelId}}/tasks/{{taskId}}/{last_segment}"
        ));
        copy = with_members(copy, &json!({ "deprecated": deprecated }));
        json_items_at_mut(&mut copy, "/responses/0/headers")?
            .extend(json_items_at_mut(&mut legacy_note, "/responses/0/headers")?.clone());
        json_items_at_mut(document, "/operations")?.push(copy);
    }

    add_header_version(document, "reviseTask")?;
    operation_mut(document, "reviseTask")?["concurrency"] = concurrency;

    let cache = operation_mut(document, "getPreferences")?["cache"].clone();

    operation_mut(document, "readTask")?["cache"] = with_members(
        cache,
        &json!({ "perCallerKind": [], "vary": [], "etag": true }),
    );

    Ok(())
}

/// Writes the items of the reference under `data`, and deprecates its cached operation, whose 304 then leaves out the
/// deprecation header.
fn envelope_the_items_and_deprecate_the_cached_operation(document: &mut Value) -> TestResult {
    let formats = json_at_mut(document, "/formats")?
        .as_object_mut()
        .ok_or("the formats are no object")?;

    for format in formats.values_mut() {
        *json_at_mut(format, "/success/item/body")? = json!({
            "kind": "object",
            "members": [{
                "name": { "kind": "text", "text": "data" },
                "value": { "kind": "slot", "slot": "payload", "path": [] },
            }],
        });
    }

    let preferences = operation_mut(document, "getPreferences")?;
    let origin = preferences["origin"].clone();

    preferences["deprecated"] =
        json!({ "since": "2026-12-31", "sunset": "2027-06-30", "origin": origin });
    let response = json_at_mut(preferences, "/responses/0")?;

    response["headers"] = json!([{
        "name": "Deprecation",
        "type": scalar("string"),
        "required": true,
        "semantic": "deprecation",
        "derivedFrom": { "derivation": "deprecation.headers", "from": [origin] },
    }]);

    Ok(())
}

/// Requires `from` of a request of the operation `id` to be the member `to` of its caller, with the refusal a compiled
/// contract declares for it.
pub(crate) fn bind(document: &mut Value, id: &str, from: &Value, to: &str) -> TestResult {
    let operation = operation_mut(document, id)?;
    let forbidden = json!({
        "code": "api.forbidden",
        "derivedFrom": { "derivation": "binding.mismatch", "from": [] },
        "roles": [{
            "role": "forbidden",
            "params": { "kind": "object", "members": [{
                "name": { "kind": "text", "text": "pointer" },
                "value": { "kind": "slot", "slot": "pointer", "path": [] },
            }] },
        }],
    });
    let errors = json_items_at_mut(operation, "/errors")?;

    errors.retain(|error| error["code"] != "api.forbidden");
    errors.push(forbidden);

    json_items_at_mut(operation, "/bindings")?.push(json!({
        "from": from,
        "to": { "in": "principal", "name": to },
        "origin": { "layer": "api", "pointer": "/bindings" },
    }));

    Ok(())
}

/// Binds a value of each presence to a caller who always has the member, may lack it, or may be absent.
fn bind_the_caller(document: &mut Value) -> TestResult {
    json_items_at_mut(document, "/schemas/UserPrincipal/properties")?.push(property(
        "deputyId",
        &with_members(text(), &json!({ "nullable": true })),
        &json!({}),
    ));
    accept_null(document, "TaskQuery", "text")?;

    bind(
        document,
        "assignTask",
        &json!({ "in": "body", "name": "userId" }),
        "userId",
    )?;
    bind(
        document,
        "getChannel",
        &json!({ "in": "path", "name": "channelId" }),
        "userId",
    )?;
    bind(
        document,
        "searchTasks",
        &json!({ "in": "body", "name": "text" }),
        "deputyId",
    )?;

    bind(
        document,
        "searchTasks",
        &json!({ "in": "query", "name": "note" }),
        "userId",
    )
}

/// Has the right of `/effort` of the reply of `assignTask` asked of a member that is never a text.
fn ask_the_right_of_a_member_by_what_is_no_text(document: &mut Value) -> TestResult {
    let assign = operation_mut(document, "assignTask")?;

    *json_at_mut(assign, "/fieldRights/0/subject/source/name")? = json!("version");

    Ok(())
}

/// Has `getTasksBatch` ask, for the state of each task, a right that guests may have, and adds `previewTasks`, its copy for
/// anyone.
fn show_the_state_of_tasks_to_guests(document: &mut Value) -> TestResult {
    let see_state = with_members(
        json_at_mut(document, "/rights/tasks.seeEffort")?.clone(),
        &json!({ "id": "tasks.seeState", "guest": "The state of a shared task is no secret." }),
    );

    json_at_mut(document, "/rights")?
        .as_object_mut()
        .ok_or("the rights are no object")?
        .insert("tasks.seeState".to_owned(), see_state);

    let batch = operation_mut(document, "getTasksBatch")?;
    let state_right = with_members(
        json_at_mut(batch, "/fieldRights/0")?.clone(),
        &json!({ "pointer": "/state", "right": "tasks.seeState" }),
    );

    json_items_at_mut(batch, "/fieldRights")?.push(state_right);

    let mut preview = batch.clone();

    *json_at_mut(&mut preview, "/id")? = json!("previewTasks");
    *json_at_mut(&mut preview, "/name/segments")? = json!(["preview", "tasks"]);
    *json_at_mut(&mut preview, "/path")? = json!("/v1/channels/{channelId}/tasks/preview");
    *json_at_mut(&mut preview, "/callerKinds")? = json!(["anonymous"]);
    *json_at_mut(&mut preview, "/params/header")? = json!([]);
    *json_at_mut(&mut preview, "/access")? = json!({
        "kind": "public",
        "reason": "Anyone may look.",
        "origin": { "layer": "api", "pointer": "/access" },
    });
    json_items_at_mut(&mut preview, "/errors")?
        .retain(|error| error["code"] != "api.unauthenticated");
    json_items_at_mut(document, "/operations")?.push(preview);

    Ok(())
}

/// The reference contract, with each presence of a parameter, a secret in each part of a call, an anonymous caller, and
/// a list and a table of values that Go does not check by itself.
/// Answers every written form, without the members of the reference contract Go has no step for yet.
pub(crate) fn answer_every_form_go_writes(document: &mut Value) -> TestResult {
    answer_every_written_form(document)?;

    for (id, member) in [("listTasks", "filteredBy"), ("searchTasks", "budgetMs")] {
        operation_mut(document, id)?
            .as_object_mut()
            .ok_or("the operation is no object")?
            .remove(member)
            .ok_or_else(|| format!("{id} has no {member}"))?;
    }

    Ok(())
}

/// Has `createTask` ask its right of the effort of the planning of its body too, a member below the top level.
fn restrict_a_member_of_a_planning(document: &mut Value) -> TestResult {
    let optional = json!({ "optional": true });

    add_object(
        document,
        "Planning",
        &["planning"],
        &[property("effort", &scalar("integer"), &optional)],
    )?;
    json_items_at_mut(document, "/schemas/CreateTask/properties")?.push(property(
        "planning",
        &reference("Planning"),
        &optional,
    ));

    let rights = json_items_at_mut(operation_mut(document, "createTask")?, "/fieldRights")?;
    let mut nested = rights.first().ok_or("createTask asks no right")?.clone();

    *json_at_mut(&mut nested, "/pointer")? = json!("/planning/effort");
    rights.push(nested);

    Ok(())
}

pub(crate) fn contract_with_every_call() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        let secret = with_members(text(), &json!({ "sensitive": true }));
        let date_time = with_members(text(), &json!({ "format": "date-time" }));
        let labels = json!({ "kind": "array", "items": text() });

        answer_every_form_go_writes(document)?;
        reject_stripped_fields(document)?;
        envelope_the_items_and_deprecate_the_cached_operation(document)?;
        add_object(
            document,
            "Key",
            &["key"],
            &[
                property("name", &text(), &json!({})),
                property("secret", &secret, &json!({})),
            ],
        )?;

        let search = operation_mut(document, "searchTasks")?;

        *json_at_mut(search, "/params/query")? = json!([
            param("count", &scalar("integer"), true),
            param("labels", &labels, false),
            param("since", &date_time, false),
            param(
                "note",
                &with_members(text(), &json!({ "nullable": true })),
                false
            ),
            param("token", &secret, true),
        ]);

        let draft = operation_mut(document, "getDraft")?;

        *json_at_mut(draft, "/responses/0/body")? = reference("Key");
        discard_a_draft_as_anyone(document)?;
        add_header_version(document, "deleteDraft")?;
        clamp_the_limit(document, "listTasks")?;
        accept_null(document, "CreateTask", "effort")?;
        restrict_a_member_of_a_planning(document)?;
        import_tasks(document)?;
        add_versioned_copies(document)?;
        show_the_state_of_tasks_to_guests(document)?;
        add_proof(document, "updateTask")?;
        add_proof_beside_a_union(document)?;
        add_empty_variant_to_a_principal(document)?;

        open_to_guests(document, "getChannel", "anonymous")?;
        open_to_guests(document, "getPreferences", "anonymous")?;
        open_to_guests(document, "getTasksBatch", "anonymous")?;
        open_to_guests(document, "listChannels", "reject")?;
        open_to_guests(document, "deleteDraft", "reject")?;

        // A refused credential answers nothing there, so a compiled contract declares no code for it.
        for id in ["getChannel", "getPreferences", "getTasksBatch"] {
            json_items_at_mut(operation_mut(document, id)?, "/errors")?
                .retain(|error| error["code"] != "api.unauthenticated");
        }

        cache_for_each_caller(document)?;
        ask_the_right_of_a_member_by_what_is_no_text(document)?;
        refuse_a_credential_with_another_code(document, "listChannels")?;
        bind_the_caller(document)?;

        add_error(document, "key.sealed", &json!({ "params": "Key" }))
    })
}
