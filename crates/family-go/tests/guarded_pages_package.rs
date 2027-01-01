//! The package `guardedpages` of `go/familytest`: pages whose items hold members that ask a right. The tests of
//! `go/familytest` call what it serves.

mod familytest;
mod printed_package;

use seampact_family_go::ServerPackage;
use seampact_ir::ContractIr;
use seampact_target_testing::{
    TestResult, add_declaration, add_object, json_at_mut, json_items_at_mut, operation_mut,
    property, reference, reference_ir_with, text, with_members,
};
use serde_json::{Value, json};

const PACKAGE: ServerPackage<'static> = ServerPackage {
    name: "guardedpages",
    schemas_path: "github.com/jubasse/seampact/go/familytest/generated/guardedpages/schemas",
};

/// Has the cursor style ask a total of the handler, and write it in the body and in a header.
fn count_the_items_of_a_cursor_page(document: &mut Value) -> TestResult {
    let slot = |name: &str| json!({ "kind": "slot", "slot": name, "path": [] });
    let member =
        |name: &str| json!({ "name": { "kind": "text", "text": name }, "value": slot(name) });
    let style = json_at_mut(document, "/pagings/cursor")?;

    *json_at_mut(style, "/handlerResult")? = json!(["nextCursor", "total"]);
    *json_at_mut(style, "/response/body")? =
        json!({ "kind": "object", "members": [member("items"), member("total")] });
    *json_at_mut(style, "/response/headers")? =
        json!([{ "name": "X-Total-Count", "value": slot("total") }]);

    Ok(())
}

/// Puts the member `x/y` of a task behind a right no guest has, and the member `a~b` of each of its steps behind a
/// right a guest may have. A step is in a list: no map is generated yet.
fn guard_odd_names_at_two_depths(document: &mut Value) -> TestResult {
    let optional = json!({ "optional": true });
    let integer = json!({ "kind": "scalar", "type": "integer", "refinements": {} });
    let id = with_members(text(), &json!({ "format": "uuid" }));
    let steps = json!({ "kind": "array", "items": reference("Step") });

    add_object(
        document,
        "Step",
        &["step"],
        &[
            property("stepId", &id, &json!({})),
            property("a~b", &integer, &optional),
        ],
    )?;
    json_items_at_mut(document, "/schemas/Task/properties")?.extend([
        property("x/y", &integer, &optional),
        property("steps", &steps, &optional),
    ]);
    add_declaration(
        document,
        "/rights",
        "tasks.seeEffort",
        "tasks.seeStep",
        &json!({ "guest": "A step of a shared task is no secret." }),
    )?;

    let rights = json_items_at_mut(operation_mut(document, "listTasks")?, "/fieldRights")?;
    let effort = rights.first().ok_or("listTasks asks no right")?.clone();
    let of_a_step = json!({
        "pointer": "/steps/*/a~0b",
        "right": "tasks.seeStep",
        "subject": { "source": { "in": "holderField", "name": "stepId" } },
    });

    *rights = vec![
        with_members(effort.clone(), &json!({ "pointer": "/x~1y" })),
        with_members(effort, &of_a_step),
    ];

    Ok(())
}

fn renamed(operation: &Value, id: &str, segments: [&str; 2], path: &str) -> TestResult<Value> {
    let mut copy = operation.clone();

    *json_at_mut(&mut copy, "/id")? = json!(id);
    *json_at_mut(&mut copy, "/name/segments")? = json!(segments);
    *json_at_mut(&mut copy, "/path")? = json!(path);

    Ok(copy)
}

/// A copy of `list_tasks` that guests may call.
fn explore_tasks(list_tasks: &Value) -> TestResult<Value> {
    let mut explore = renamed(
        list_tasks,
        "exploreTasks",
        ["explore", "tasks"],
        "/v1/channels/{channelId}/tasks/explore",
    )?;
    let access = json_at_mut(&mut explore, "/access")?;

    *access = with_members(
        access.clone(),
        &json!({ "kind": "optional", "reason": "Anyone may look.", "onRefused": "reject" }),
    );
    *json_at_mut(&mut explore, "/scopes")? = json!([]);

    Ok(explore)
}

/// A copy of `list_tasks` that writes under the idempotency of `create_task`.
fn find_tasks(list_tasks: &Value, create_task: &Value) -> TestResult<Value> {
    let mut find = renamed(
        list_tasks,
        "findTasks",
        ["find", "tasks"],
        "/v1/channels/{channelId}/tasks/find",
    )?;
    let written = json!({
        "method": "post",
        "safe": false,
        "idempotency": create_task["idempotency"],
    });

    find = with_members(find, &written);

    for (list, key, name) in [
        ("/params/header", "name", "Idempotency-Key"),
        ("/errors", "code", "api.idempotency_in_progress"),
        ("/errors", "code", "api.idempotency_key_reused"),
        ("/responses/0/headers", "name", "Idempotency-Replayed"),
    ] {
        let declared = create_task
            .pointer(list)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|item| item[key] == name)
            .ok_or_else(|| format!("createTask has no {name}"))?
            .clone();

        json_items_at_mut(&mut find, list)?.push(declared);
    }

    Ok(find)
}

fn contract_with_guarded_pages() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        count_the_items_of_a_cursor_page(document)?;
        guard_odd_names_at_two_depths(document)?;

        let create_task = operation_mut(document, "createTask")?.clone();
        let list = operation_mut(document, "listTasks")?;

        // No step asks the right that filters a list yet.
        list.as_object_mut()
            .ok_or("listTasks is no object")?
            .remove("filteredBy");

        let list = list.clone();

        *json_items_at_mut(document, "/operations")? = vec![
            explore_tasks(&list)?,
            find_tasks(&list, &create_task)?,
            list,
        ];

        Ok(())
    })
}

#[test]
fn the_committed_package_has_every_guarded_page() -> TestResult {
    let (files, refusals) = printed_package::printed(&contract_with_guarded_pages()?, PACKAGE)?;

    assert_eq!(refusals, []);

    files.assert_committed("guardedpages")
}
