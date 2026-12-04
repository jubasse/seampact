//! The `ts` target's forms the oracle's `family-ts-*` cases do not reach, on the reference
//! contract with one edit each.

use seampact_gen_ts::{TS, TYPES_ARTEFACT};
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactSet, Descriptor, GenerateRequest, Generated, Generator, TargetFailure,
};
use seampact_target_testing::{
    TestResult, file_text, json_at_mut, json_items_at_mut, operation_index, reference_ir_with,
    refusals_of,
};
use serde_json::{Value, json};

/// The reference contract every test edits.
const TASKS_API: &str = "tasks";

fn generate_types(ir: &ContractIr) -> Result<Generated, TargetFailure> {
    let artefacts = ArtefactSet::new([TYPES_ARTEFACT.as_str().to_owned()]);

    TS.generate(&GenerateRequest::new(ir).with_artefacts(&artefacts))
}

/// Replaces the sort role of `listTasks` and the query parameters its style sends.
fn with_sort_role(document: &mut Value, role: &Value, parameter_names: &[&str]) -> TestResult {
    let roles = json_items_at_mut(document, "/pagings/cursor/request")?;
    let sort_index = roles
        .iter()
        .position(|candidate| candidate.get("role") == Some(&json!("sort")))
        .ok_or("the cursor style has no sort role")?;

    roles.splice(sort_index..=sort_index, [role.clone()]);

    let list = operation_index(document, "listTasks")?;
    let query = json_items_at_mut(document, &format!("/operations/{list}/params/query"))?;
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
    let ir = reference_ir_with(TASKS_API, |document| {
        let properties = json_items_at_mut(document, "/schemas/PaymentEvent/properties")?;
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
    let ir = reference_ir_with(TASKS_API, |document| {
        created_index = operation_index(document, "createTask")?;

        let headers = json_items_at_mut(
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
    let ir = reference_ir_with(TASKS_API, |document| {
        let not_found = json_at_mut(document, "/errors/api.not_found")?.clone();

        json_at_mut(document, "/errors")?["api.notFound"] = not_found;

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
    let ir = reference_ir_with(TASKS_API, |document| {
        get_index = operation_index(document, "getTask")?;
        *json_at_mut(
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
    let ir = reference_ir_with(TASKS_API, |document| {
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
    let ir = reference_ir_with(TASKS_API, |document| {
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
    let ir = reference_ir_with(TASKS_API, |document| {
        *json_at_mut(document, "/pagings/cursor/handlerResult")? =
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
    let ir = reference_ir_with(TASKS_API, |document| {
        search_index = operation_index(document, "searchTasks")?;

        let headers = json_items_at_mut(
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
    let ir = reference_ir_with(TASKS_API, |document| {
        for (id, words) in [("10", ["numbered", "ten"]), ("2", ["numbered", "two"])] {
            let mut schema = json_at_mut(document, "/schemas/PaymentEvent")?.clone();

            schema["id"] = json!(id);
            schema["name"]["segments"] = json!(words);
            json_at_mut(document, "/schemas")?[id] = schema;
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

#[test]
fn every_option_key_is_refused_by_name() {
    let options = JsonValue::object([("a", JsonValue::Bool(true)), ("b", JsonValue::Bool(true))]);
    let Err(TargetFailure::Refused(refused)) =
        seampact_target::TargetDefinition::parse_options(&TS, Some(&options))
    else {
        panic!("the options should be refused");
    };
    let found: Vec<_> = refused
        .0
        .iter()
        .map(|refusal| (refusal.code.as_str(), refusal.member.as_deref()))
        .collect();

    assert_eq!(
        found,
        [
            ("options.unknown", Some("/a")),
            ("options.unknown", Some("/b"))
        ]
    );
}
