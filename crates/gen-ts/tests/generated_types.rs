//! The `ts` target's forms the oracle's `family-ts-*` cases do not reach, on the reference
//! contract with one edit each.

use std::error::Error;

use seampact_gen_ts::TS;
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactSet, Descriptor, GenerateRequest, Generated, Generator, Refusal, TargetFailure,
};
use serde_json::{Value, json};

type TestResult<Output = ()> = Result<Output, Box<dyn Error>>;

const TASKS_IR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/reference/ir/tasks.json"
);

const TYPES_ARTEFACT: &str = "types";

/// The reference `tasks` contract after `edit`, as a decoded IR.
fn tasks_ir(edit: impl FnOnce(&mut Value) -> TestResult) -> TestResult<ContractIr> {
    let text = std::fs::read_to_string(TASKS_IR)?;
    let mut document: Value = serde_json::from_str(&text)?;

    edit(&mut document)?;

    Ok(ContractIr::from_json_text(&document.to_string())?)
}

fn at<'document>(
    document: &'document mut Value,
    pointer: &str,
) -> TestResult<&'document mut Value> {
    document
        .pointer_mut(pointer)
        .ok_or_else(|| format!("the IR has no {pointer}").into())
}

fn items_at<'document>(
    document: &'document mut Value,
    pointer: &str,
) -> TestResult<&'document mut Vec<Value>> {
    at(document, pointer)?
        .as_array_mut()
        .ok_or_else(|| format!("{pointer} is no array").into())
}

fn operation_index(document: &Value, operation_id: &str) -> TestResult<usize> {
    document
        .get("operations")
        .and_then(Value::as_array)
        .and_then(|operations| {
            operations
                .iter()
                .position(|operation| operation.get("id") == Some(&json!(operation_id)))
        })
        .ok_or_else(|| format!("the IR has no operation {operation_id}").into())
}

fn generate_types(ir: &ContractIr) -> Result<Generated, TargetFailure> {
    let artefacts = ArtefactSet::new([TYPES_ARTEFACT.to_owned()]);

    TS.generate(&GenerateRequest::new(ir).with_artefacts(&artefacts))
}

fn refusals_of(failure: TargetFailure) -> TestResult<Vec<Refusal>> {
    match failure {
        TargetFailure::Refused(refused) => Ok(refused.0),
        TargetFailure::Internal(error) => Err(format!("expected refusals, got {error}").into()),
    }
}

fn file_text(generated: &Generated, path: &str) -> TestResult<String> {
    generated
        .files
        .iter()
        .find(|file| file.path == path)
        .map(|file| file.contents.clone())
        .ok_or_else(|| format!("the target wrote no {path}").into())
}

/// Replaces the sort role of `listTasks` and the query parameters its style sends.
fn with_sort_role(document: &mut Value, role: &Value, parameter_names: &[&str]) -> TestResult {
    let roles = items_at(document, "/pagings/cursor/request")?;
    let sort_index = roles
        .iter()
        .position(|candidate| candidate.get("role") == Some(&json!("sort")))
        .ok_or("the cursor style has no sort role")?;

    roles.splice(sort_index..=sort_index, [role.clone()]);

    let list = operation_index(document, "listTasks")?;
    let query = items_at(document, &format!("/operations/{list}/params/query"))?;
    let sort_parameter = query
        .iter()
        .find(|parameter| parameter.get("name") == Some(&json!("sort")))
        .cloned()
        .ok_or("listTasks has no sort parameter")?;

    query.retain(|parameter| parameter.get("name") != Some(&json!("sort")));

    for name in parameter_names {
        let mut parameter = sort_parameter.clone();
        let members = parameter
            .as_object_mut()
            .ok_or("a parameter is no object")?;

        members.insert("name".to_owned(), json!(name));

        // The compiler types a pair sort as the list; every other style sends text.
        if role.get("style") != Some(&json!("pair")) {
            members.insert(
                "type".to_owned(),
                json!({ "kind": "scalar", "type": "string", "refinements": {} }),
            );
        }

        query.push(parameter);
    }

    Ok(())
}

fn text_header(name: &str) -> Value {
    json!({
        "name": name,
        "required": false,
        "type": { "kind": "scalar", "type": "string", "refinements": {} },
    })
}

#[test]
fn a_nullable_opaque_property_generates_as_the_unknown_value_it_already_is() -> TestResult {
    let ir = tasks_ir(|document| {
        let properties = items_at(document, "/schemas/PaymentEvent/properties")?;
        let data = properties
            .iter_mut()
            .find(|property| property.get("name") == Some(&json!("data")))
            .ok_or("PaymentEvent lost its opaque data")?;

        data["nullable"] = json!(true);

        Ok(())
    })?;

    let generated = generate_types(&ir)?;

    assert!(file_text(&generated, "schemas.ts")?.contains("data: unknown;"));

    Ok(())
}

#[test]
fn a_response_header_the_route_writes_itself_is_refused_by_name() -> TestResult {
    let mut created_index = 0;
    let ir = tasks_ir(|document| {
        created_index = operation_index(document, "createTask")?;

        let headers = items_at(
            document,
            &format!("/operations/{created_index}/responses/0/headers"),
        )?;

        headers.push(text_header("Location"));

        Ok(())
    })?;
    let created = ir
        .operations
        .get(created_index)
        .ok_or("createTask is gone")?;
    let header_count = created
        .responses
        .first()
        .ok_or("no response")?
        .headers
        .len();

    let refusals = refusals_of(generate_types(&ir).unwrap_err())?;

    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].code, "response.header.unsupported");
    assert_eq!(
        refusals[0].member.as_deref(),
        Some(
            format!(
                "/operations/{created_index}/responses/0/headers/{}",
                header_count - 1
            )
            .as_str()
        )
    );
    assert_eq!(
        refusals[0]
            .operation
            .as_ref()
            .map(seampact_ir::OperationId::as_str),
        Some("createTask")
    );

    Ok(())
}

#[test]
fn two_error_codes_whose_words_give_one_error_code_key_are_refused_by_name() -> TestResult {
    let ir = tasks_ir(|document| {
        let not_found = at(document, "/errors/api.not_found")?.clone();

        at(document, "/errors")?["api.notFound"] = not_found;

        Ok(())
    })?;

    let refusals = refusals_of(generate_types(&ir).unwrap_err())?;

    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].code, "errorCode.key.duplicate");
    assert_eq!(
        refusals[0].message,
        "The error codes 'api.notFound' and 'api.not_found' both give the key 'ApiNotFound' of the ErrorCode constant."
    );
    // A decoded IR iterates its errors in IR order, so the code with `F` comes before `_`.
    assert_eq!(refusals[0].member.as_deref(), Some("/errors/api.not_found"));

    Ok(())
}

#[test]
fn a_status_without_a_registered_reason_phrase_is_refused_by_name() -> TestResult {
    let mut get_index = 0;
    let ir = tasks_ir(|document| {
        get_index = operation_index(document, "getTask")?;
        *at(
            document,
            &format!("/operations/{get_index}/responses/0/status"),
        )? = json!(299);

        Ok(())
    })?;

    let refusals = refusals_of(generate_types(&ir).unwrap_err())?;

    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].code, "status.reasonPhrase.unknown");
    assert_eq!(
        refusals[0].member.as_deref(),
        Some(format!("/operations/{get_index}/responses/0/status").as_str())
    );
    assert_eq!(
        refusals[0]
            .operation
            .as_ref()
            .map(seampact_ir::OperationId::as_str),
        Some("getTask")
    );

    Ok(())
}

#[test]
fn a_pair_sort_parameter_takes_a_declared_key_and_a_direction_only() -> TestResult {
    let ir = tasks_ir(|document| {
        with_sort_role(
            document,
            &json!({ "in": "query", "role": "sort", "name": "sort", "style": "pair" }),
            &["sort"],
        )
    })?;

    let input = file_text(&generate_types(&ir)?, "operations/input.ts")?;

    assert!(
        input.contains(r#"sort?: ("createdAt,asc" | "createdAt,desc")[];"#),
        "{input}"
    );

    Ok(())
}

#[test]
fn a_keyed_sort_parameter_takes_a_direction_per_key_and_replaces_the_first_placeholder_only()
-> TestResult {
    let ir = tasks_ir(|document| {
        with_sort_role(
            document,
            &json!({ "in": "query", "role": "sort", "name": "sort[{key}]{key}", "style": "keyed" }),
            &["sort[createdAt]{key}"],
        )
    })?;

    let input = file_text(&generate_types(&ir)?, "operations/input.ts")?;

    assert!(
        input.contains(r#""sort[createdAt]{key}"?: "asc" | "desc";"#),
        "{input}"
    );

    Ok(())
}

#[test]
fn a_page_styles_handler_results_are_typed_beside_the_items() -> TestResult {
    let ir = tasks_ir(|document| {
        *at(document, "/pagings/cursor/handlerResult")? =
            json!(["nextCursor", "previousCursor", "total", "more"]);

        Ok(())
    })?;

    let output = file_text(&generate_types(&ir)?, "operations/output.ts")?;

    for member in [
        "nextCursor?: string;",
        "previousCursor?: string;",
        "total: number;",
        "more: boolean;",
    ] {
        assert!(output.contains(member), "{member} in {output}");
    }

    Ok(())
}

#[test]
fn two_headers_that_differ_only_by_a_non_ascii_case_are_declared_twice() -> TestResult {
    let mut search_index = 0;
    let ir = tasks_ir(|document| {
        search_index = operation_index(document, "searchTasks")?;

        let headers = items_at(
            document,
            &format!("/operations/{search_index}/params/header"),
        )?;

        headers.push(text_header("X-İ"));
        headers.push(text_header("x-i\u{307}"));

        Ok(())
    })?;
    let header_count = ir
        .operations
        .get(search_index)
        .ok_or("searchTasks is gone")?
        .params
        .header
        .len();

    let refusals = refusals_of(generate_types(&ir).unwrap_err())?;

    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].code, "header.name.duplicate");
    assert_eq!(
        refusals[0].message,
        format!(
            "The header 'x-i\u{307}' is declared twice, compared without regard to case in operation 'searchTasks' at /operations/{search_index}/params/header/{}/name.",
            header_count - 1
        )
    );

    Ok(())
}

#[test]
fn an_integer_like_schema_id_leads_the_descriptor_in_ascending_order() -> TestResult {
    let ir = tasks_ir(|document| {
        for (id, words) in [("10", ["numbered", "ten"]), ("2", ["numbered", "two"])] {
            let mut schema = at(document, "/schemas/PaymentEvent")?.clone();

            schema["id"] = json!(id);
            schema["name"]["segments"] = json!(words);
            at(document, "/schemas")?[id] = schema;
        }

        Ok(())
    })?;

    let descriptors = TS.describe(&ir, &JsonValue::object([]))?;
    let Some(Descriptor::Types(types)) = &descriptors.types else {
        return Err("the ts target describes no types".into());
    };
    let ids: Vec<&str> = types.schemas.keys().map(String::as_str).collect();

    assert_eq!(ids.first(), Some(&"2"));
    assert_eq!(ids.get(1), Some(&"10"));

    Ok(())
}
