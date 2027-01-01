//! The package `pages` of `go/familytest`: the paging reference with the styles and the forms of a page it lacks. The
//! tests of `go/familytest` call what it serves.

mod familytest;
mod printed_package;

use seampact_family_go::ServerPackage;
use seampact_ir::ContractIr;
use seampact_target_testing::{
    TestResult, add_object, json_at_mut, json_items_at_mut, operation_mut, property, reference,
    reference_ir_with, text, with_members,
};
use serde_json::{Value, json};

const PACKAGE: ServerPackage<'static> = ServerPackage {
    name: "pages",
    schemas_path: "github.com/jubasse/seampact/go/familytest/generated/pages/schemas",
};

fn origin(pointer: &str) -> Value {
    json!({ "layer": "shared", "pointer": pointer })
}

fn slot(name: &str) -> Value {
    json!({ "kind": "slot", "slot": name, "path": [] })
}

fn object(members: &[(&str, Value)]) -> Value {
    let members: Vec<Value> = members
        .iter()
        .map(|(name, value)| json!({ "name": { "kind": "text", "text": name }, "value": value }))
        .collect();

    json!({ "kind": "object", "members": members })
}

fn link_relations() -> Value {
    json!([
        { "rel": "next", "role": "next" },
        { "rel": "prev", "role": "previous" },
        { "rel": "first", "role": "first" },
        { "rel": "last", "role": "last" },
    ])
}

/// Adds the numbered style of the Laravel pack, the numbered style of GitHub without its sort, a style by offset which
/// also writes the total in a header, and a style by cursor which links the pages around.
fn add_styles(document: &mut Value) -> TestResult {
    let numbered = |limit: &str| {
        json!([
            { "role": "page", "in": "query", "name": "page", "base": 1 },
            { "role": "limit", "in": "query", "name": limit },
        ])
    };
    let laravel_body = object(&[
        ("data", slot("items")),
        (
            "links",
            object(&[
                ("first", slot("first")),
                ("last", slot("last")),
                ("prev", slot("previous")),
                ("next", slot("next")),
            ]),
        ),
        (
            "meta",
            object(&[
                ("current_page", slot("page")),
                ("from", slot("from")),
                ("last_page", slot("totalPages")),
                ("path", slot("path")),
                ("per_page", slot("limit")),
                ("to", slot("to")),
                ("total", slot("total")),
            ]),
        ),
    ]);
    let total = json!(["total"]);
    let styles = [
        json!({
            "id": "laravelPages",
            "handlerResult": total,
            "position": "page",
            "absent": "null",
            "request": numbered("per_page"),
            "response": { "body": laravel_body, "headers": [], "links": [], "meta": [] },
        }),
        json!({
            "id": "githubPages",
            "handlerResult": total,
            "position": "page",
            "absent": "omit",
            "request": numbered("per_page"),
            "response": { "body": slot("items"), "headers": [], "links": link_relations(), "meta": [] },
        }),
        json!({
            "id": "offsetPages",
            "handlerResult": total,
            "position": "offset",
            "absent": "omit",
            "request": [
                { "role": "offset", "in": "query", "name": "offset" },
                { "role": "limit", "in": "query", "name": "limit" },
            ],
            "response": {
                "body": slot("items"),
                "headers": [{ "name": "X-Total-Count", "value": slot("total") }],
                "links": link_relations(),
                "meta": [],
            },
        }),
        json!({
            "id": "linkedPages",
            "handlerResult": ["nextCursor", "previousCursor"],
            "position": "cursor",
            "absent": "omit",
            "request": [
                { "role": "after", "in": "query", "name": "starting_after" },
                { "role": "before", "in": "query", "name": "ending_before" },
                { "role": "limit", "in": "query", "name": "limit" },
            ],
            "response": {
                "body": slot("items"),
                "headers": [],
                "links": [{ "rel": "next", "role": "next" }, { "rel": "prev", "role": "previous" }],
                "meta": [],
            },
        }),
    ];
    let pagings = json_at_mut(document, "/pagings")?
        .as_object_mut()
        .ok_or("the paging styles are no object")?;

    for style in styles {
        let id = style
            .get("id")
            .and_then(Value::as_str)
            .ok_or("a style has no id")?
            .to_owned();
        let common = json!({ "origin": origin(&format!("/pagings/{id}")) });

        pagings.insert(id, with_members(style, &common));
    }

    Ok(())
}

/// Pages the operation `id` by `style`, whose position and limit are the query parameters `names`.
fn page_by(document: &mut Value, id: &str, style: &str, names: [&str; 2]) -> TestResult {
    let operation = operation_mut(document, id)?;

    *json_at_mut(operation, "/paging/style")? = json!(style);

    if let Some(paging) = operation.get_mut("paging").and_then(Value::as_object_mut) {
        paging.remove("token");
    }

    let parameters = json_items_at_mut(operation, "/params/query")?;
    let limit = parameters
        .iter()
        .find(|parameter| parameter.get("name") == Some(&json!("limit")))
        .ok_or_else(|| format!("{id} reads no limit"))?
        .clone();
    let [position_name, limit_name] = names;
    let minimum = if position_name == "offset" { "0" } else { "1" };
    let mut position = with_members(limit.clone(), &json!({ "name": position_name }));

    *json_at_mut(&mut position, "/type/refinements")? = json!({ "minimum": minimum });
    *parameters = vec![
        position,
        with_members(limit, &json!({ "name": limit_name })),
    ];

    Ok(())
}

/// Adds `listThreads`, a copy of `listNotes` paged by a style that links the pages around.
fn add_a_list_with_linked_cursors(document: &mut Value) -> TestResult {
    let mut threads = operation_mut(document, "listNotes")?.clone();

    *json_at_mut(&mut threads, "/id")? = json!("listThreads");
    *json_at_mut(&mut threads, "/name/segments")? = json!(["list", "threads"]);
    *json_at_mut(&mut threads, "/path")? = json!("/paging/v1/threads");
    *json_at_mut(&mut threads, "/paging/style")? = json!("linkedPages");
    json_items_at_mut(document, "/operations")?.push(threads);

    declare_link(document, "listThreads", "linkedPages")
}

/// Gives the operation `id` a text filter and a repeated one, which its links keep as the client wrote them.
fn add_filters(document: &mut Value, id: &str) -> TestResult {
    let parameters = json_items_at_mut(operation_mut(document, id)?, "/params/query")?;
    let derived = parameters
        .first()
        .ok_or_else(|| format!("{id} reads no query"))?["derivedFrom"]
        .clone();
    let words = json!({ "kind": "array", "items": text() });

    for (name, type_use) in [("q", text()), ("tag", words)] {
        parameters.push(json!({
            "name": name,
            "required": false,
            "type": type_use,
            "derivedFrom": derived,
            "wire": { "kind": "text", "style": "form", "explode": true, "brackets": false },
        }));
    }

    Ok(())
}

/// Adds the header `name` to the page of the operation `id`, as the handler answers it.
fn declare_header(document: &mut Value, id: &str, name: &str, required: bool) -> TestResult {
    let operation = operation_mut(document, id)?;
    let origin = operation["origin"].clone();

    json_items_at_mut(operation, "/responses/0/headers")?.push(json!({
        "name": name,
        "type": { "kind": "scalar", "type": "string", "refinements": {} },
        "required": required,
        "origin": origin,
    }));

    Ok(())
}

/// Declares the `Link` header a compiled contract writes for a style with link relations.
fn declare_link(document: &mut Value, id: &str, style: &str) -> TestResult {
    declare_header(document, id, "Link", false)?;

    let header = json_at_mut(operation_mut(document, id)?, "/responses/0/headers/0")?;

    header["derivedFrom"] = json!({
        "derivation": "paging.params",
        "from": [origin(&format!("/pagings/{style}"))],
    });

    Ok(())
}

/// Gives a note a member whose name no Go field has as written, and one whose schema is named as the page of
/// `listNotes`.
fn add_the_odd_members_of_a_note(document: &mut Value) -> TestResult {
    add_object(
        document,
        "ListNotesPage",
        &["list", "notes", "page"],
        &[property("shelf", &text(), &json!({}))],
    )?;

    let members = json_items_at_mut(document, "/schemas/Note/properties")?;

    members.push(property("x/y", &text(), &json!({ "optional": true })));
    members.push(property(
        "origin",
        &reference("ListNotesPage"),
        &json!({ "optional": true }),
    ));

    Ok(())
}

/// Adds to `listEvents` a success that is no page.
fn add_a_success_without_a_page(document: &mut Value) -> TestResult {
    let operation = operation_mut(document, "listEvents")?;
    let page = json_at_mut(operation, "/responses/0")?.clone();
    let accepted = with_members(page, &json!({ "status": 202, "shape": "item" }));

    json_items_at_mut(operation, "/responses")?.push(accepted);

    Ok(())
}

fn contract_with_every_page() -> TestResult<ContractIr> {
    reference_ir_with("tasksPaging", |document| {
        add_styles(document)?;
        add_a_list_with_linked_cursors(document)?;
        page_by(document, "listCapped", "githubPages", ["page", "per_page"])?;
        declare_link(document, "listCapped", "githubPages")?;
        page_by(document, "listNotes", "laravelPages", ["page", "per_page"])?;
        declare_header(document, "listNotes", "X-Notebook", true)?;
        add_filters(document, "listNotes")?;
        page_by(document, "listChanges", "offsetPages", ["offset", "limit"])?;
        declare_header(document, "listChanges", "X-Feed", true)?;
        add_the_odd_members_of_a_note(document)?;
        add_a_success_without_a_page(document)
    })
}

#[test]
fn the_committed_package_has_every_page() -> TestResult {
    let (files, refusals) = printed_package::printed(&contract_with_every_page()?, PACKAGE)?;

    assert_eq!(refusals, []);

    files.assert_committed("pages")
}
