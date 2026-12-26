//! The fetch client's plan: what it reads of an operation, and the forms it refuses by name.

use seampact_ir::{ContractIr, ErrorCode};
use seampact_plan::QueryListWire;
use seampact_plan::client::{
    FactSource, PayloadShape, PlannedOperation, QueryParamPlan, QueryParamWire, SuccessPlan,
    plan_operation, refuse_format_forms,
};
use seampact_target::{IrLocation, Refusal};
use seampact_target_testing::{
    TestResult, json_at_mut, json_items_at_mut, operation_index, reference_ir_with,
};
use serde_json::{Value, json};

const NOT_MODIFIED_STATUS: i64 = 304;

fn plan_of(ir: &ContractIr, operation_id: &str) -> TestResult<(PlannedOperation, Vec<Refusal>)> {
    let (index, operation) = ir
        .operations
        .iter()
        .enumerate()
        .find(|(_, operation)| operation.id.as_str() == operation_id)
        .ok_or("no such operation")?;
    let mut refusals: Vec<Refusal> = Vec::new();
    let planned = plan_operation(
        operation,
        ir,
        &IrLocation::operation_location(index, operation.id.clone()),
        &mut refusals,
    );

    Ok((planned, refusals))
}

fn codes(refusals: &[Refusal]) -> Vec<&str> {
    refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect()
}

fn edited_plan(
    api: &str,
    operation_id: &str,
    edit: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<(PlannedOperation, Vec<Refusal>)> {
    let mut edit_target = Some(edit);
    let ir = reference_ir_with(api, |document| {
        let index = operation_index(document, operation_id)?;
        let operation = json_at_mut(document, &format!("/operations/{index}"))?;

        match edit_target.take() {
            Some(edit) => edit(operation),
            None => Ok(()),
        }
    })?;

    plan_of(&ir, operation_id)
}

#[test]
fn plans_the_reference_list_as_a_cursor_page_with_a_repeated_list_query() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let (planned, refusals) = plan_of(&ir, "listTasks")?;

    assert_eq!(codes(&refusals), Vec::<&str>::new());
    assert_eq!(
        planned.plan.query[0],
        QueryParamPlan {
            name: "state".to_owned(),
            wire: QueryParamWire::List(QueryListWire::RepeatedList),
        }
    );

    let [
        SuccessPlan::Page {
            status,
            items,
            facts,
        },
    ] = planned.plan.successes.as_slice()
    else {
        return Err("expected one page success".into());
    };
    let next_link = facts
        .iter()
        .find(|fact| fact.role == "next")
        .ok_or("no next fact")?;

    assert_eq!(*status, 200);
    assert_eq!(items, &Vec::<String>::new());
    assert_eq!(
        next_link.source,
        FactSource::Link {
            rel: "next".to_owned()
        }
    );
    assert!(!next_link.required);

    Ok(())
}

#[test]
fn plans_an_item_with_its_declared_errors_and_header_keys() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let (planned, refusals) = plan_of(&ir, "getTask")?;

    assert_eq!(codes(&refusals), Vec::<&str>::new());
    assert_eq!(planned.plan.headers[0].key, "authorization");
    assert_eq!(planned.plan.headers[0].wire_name, "Authorization");
    assert_eq!(
        planned.plan.successes,
        [SuccessPlan::Payload {
            status: 200,
            shape: PayloadShape::Item,
            payload: Vec::new(),
        }]
    );
    assert!(planned.plan.errors.iter().any(|error| error.code
        == ErrorCode::new("api.schema_invalid".to_owned())
        && error.params.as_deref() == Some(&["issues".to_owned()][..])));

    Ok(())
}

#[test]
fn error_codes_outside_the_dotted_form_are_planned_as_written() -> TestResult {
    let ir = ContractIr::from_json_text(&std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/expected/passes/derive-errors/registry/ir/shop.json"
    ))?)?;

    for (operation_id, code) in [
        ("ping", "E1042"),
        ("ping", "TASK_NOT_FOUND"),
        ("getUser", "404-gone"),
    ] {
        let (planned, refusals) = plan_of(&ir, operation_id)?;

        assert_eq!(codes(&refusals), Vec::<&str>::new(), "{operation_id}");
        assert!(
            planned
                .plan
                .errors
                .iter()
                .any(|error| error.code.as_str() == code),
            "{operation_id} plans no error {code}"
        );
    }

    Ok(())
}

#[test]
fn lowercases_a_header_key_with_the_full_unicode_mapping() -> TestResult {
    let (planned, _) = edited_plan("tasks", "getTask", |operation| {
        operation["params"]["header"][0]["name"] = json!("X-ΟΔΟΣ");

        Ok(())
    })?;

    // The final sigma takes its final form, as JavaScript's `toLowerCase` writes it.
    assert_eq!(planned.plan.headers[0].key, "x-οδος");
    assert_eq!(planned.plan.headers[0].wire_name, "X-ΟΔΟΣ");

    Ok(())
}

#[test]
fn a_form_or_multipart_body_is_refused_by_name_and_an_unknown_one_as_an_unknown_value() -> TestResult
{
    for media in ["application/x-www-form-urlencoded", "multipart/form-data"] {
        let (_, refusals) = edited_plan("tasks", "createTask", |operation| {
            operation["input"]["media"] = json!(media);

            Ok(())
        })?;

        assert!(
            codes(&refusals).contains(&"input.media.unsupported"),
            "{media}"
        );
    }

    let (planned, refusals) = edited_plan("tasks", "createTask", |operation| {
        operation["input"]["media"] = json!("text/csv");

        Ok(())
    })?;

    assert!(planned.plan.has_json_body);
    assert_eq!(codes(&refusals), ["ir.value.unknown"]);
    assert_eq!(
        refusals[0].member.as_deref(),
        Some("/operations/2/input/media")
    );

    Ok(())
}

#[test]
fn a_file_download_is_refused_by_its_shape_and_leaves_no_success() -> TestResult {
    let (planned, refusals) = edited_plan("tasks", "getTask", |operation| {
        operation["responses"][0]["shape"] = json!("binary");
        operation["responses"][0]["media"] = json!("application/pdf");

        Ok(())
    })?;

    assert!(codes(&refusals).contains(&"response.shape.unsupported"));
    assert_eq!(planned.plan.successes, []);

    Ok(())
}

#[test]
fn a_query_list_in_brackets_form_is_refused_and_left_out_of_the_plan() -> TestResult {
    let (planned, refusals) = edited_plan("tasks", "listTasks", |operation| {
        operation["params"]["query"][0]["wire"]["brackets"] = json!(true);

        Ok(())
    })?;

    assert_eq!(codes(&refusals), ["query.list.brackets.unsupported"]);
    assert!(planned.plan.query.iter().all(|param| param.name != "state"));

    Ok(())
}

#[test]
fn a_boolean_query_value_and_a_deep_object_style_are_refused_by_name() -> TestResult {
    let (_, boolean) = edited_plan("tasks", "listTasks", |operation| {
        operation["params"]["query"][0]["wire"]["kind"] = json!("boolean");

        Ok(())
    })?;
    let (_, deep) = edited_plan("tasks", "listTasks", |operation| {
        operation["params"]["query"][0]["wire"]["style"] = json!("deepObject");

        Ok(())
    })?;
    let (_, unknown) = edited_plan("tasks", "listTasks", |operation| {
        operation["params"]["query"][0]["wire"]["kind"] = json!("later");

        Ok(())
    })?;

    assert_eq!(codes(&boolean), ["query.wire.unsupported"]);
    assert_eq!(codes(&deep), ["query.style.unsupported"]);
    assert_eq!(codes(&unknown), ["ir.value.unknown"]);

    Ok(())
}

#[test]
fn a_query_param_with_no_wire_form_is_an_inconsistent_ir() -> TestResult {
    let (planned, refusals) = edited_plan("tasks", "listTasks", |operation| {
        json_at_mut(operation, "/params/query/0")?
            .as_object_mut()
            .ok_or("no object")?
            .remove("wire");

        Ok(())
    })?;

    assert_eq!(codes(&refusals), ["query.wire.missing"]);
    assert!(planned.plan.query.iter().all(|param| param.name != "state"));

    Ok(())
}

#[test]
fn a_response_header_the_client_does_not_read_is_refused_by_name() -> TestResult {
    for name in ["Location", "X-Rights-Version"] {
        let (_, refusals) = edited_plan("tasks", "updateTask", |operation| {
            json_items_at_mut(operation, "/responses/0/headers")?.push(json!({
                "name": name,
                "required": false,
                "type": { "kind": "scalar", "type": "string", "refinements": {} },
            }));

            Ok(())
        })?;

        assert_eq!(codes(&refusals), ["response.header.unsupported"], "{name}");
        assert!(refusals[0].message.contains(&format!("'{name}'")));
    }

    Ok(())
}

#[test]
fn a_deprecated_operation_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasksResponses", |_| Ok(()))?;
    let (_, refusals) = plan_of(&ir, "legacyNote")?;

    assert!(codes(&refusals).contains(&"deprecated.unsupported"));

    Ok(())
}

#[test]
fn a_degraded_parts_header_is_refused_by_name() -> TestResult {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/golden/extensions/studio.ir.json"
    ))?;
    let ir = ContractIr::from_json_text(&text)?;
    let (_, refusals) = plan_of(&ir, "profileStudio")?;

    assert!(codes(&refusals).contains(&"degradable.header.unsupported"));

    Ok(())
}

#[test]
fn an_error_code_the_registry_lacks_is_refused_and_left_out() -> TestResult {
    let (planned, refusals) = edited_plan("tasks", "getTask", |operation| {
        json_items_at_mut(operation, "/errors")?.push(json!({ "code": "api.unknown_code" }));

        Ok(())
    })?;

    assert_eq!(codes(&refusals), ["error.code.undeclared"]);
    assert!(
        planned
            .plan
            .errors
            .iter()
            .all(|error| error.code.as_str() != "api.unknown_code")
    );

    Ok(())
}

#[test]
fn a_page_without_a_paging_style_is_refused_as_inconsistent() -> TestResult {
    let (planned, refusals) = edited_plan("tasks", "listTasks", |operation| {
        json_at_mut(operation, "/paging")?
            .as_object_mut()
            .ok_or("no object")?
            .remove("style");

        Ok(())
    })?;

    assert_eq!(codes(&refusals), ["response.page.style.missing"]);
    assert_eq!(planned.plan.successes, []);

    Ok(())
}

#[test]
fn a_derived_not_modified_is_flagged_and_not_a_success() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;

    for operation in &ir.operations {
        let mut refusals: Vec<Refusal> = Vec::new();
        let planned = plan_operation(
            operation,
            &ir,
            &IrLocation::operation_location(0, operation.id.clone()),
            &mut refusals,
        );
        let answers_304 = operation
            .responses
            .iter()
            .any(|response| response.status == NOT_MODIFIED_STATUS);

        assert_eq!(planned.plan.not_modified, answers_304, "{}", operation.id);
        assert!(planned
            .plan
            .successes
            .iter()
            .all(|success| !matches!(success, SuccessPlan::Empty { status } if *status == NOT_MODIFIED_STATUS)));
    }

    Ok(())
}

fn format_with_error_body(body: Value) -> TestResult<seampact_ir::WireFormat> {
    let ir = reference_ir_with("tasks", |document| {
        json_at_mut(document, "/formats/bare/error")?["body"] = body;

        Ok(())
    })?;

    Ok(ir.formats.iter().next().ok_or("no format")?.1.clone())
}

#[test]
fn an_error_format_that_writes_no_code_is_refused_by_name() -> TestResult {
    let format = format_with_error_body(json!({ "kind": "object", "members": [] }))?;

    assert!(
        refuse_format_forms(&format)
            .iter()
            .any(|refusal| refusal.code == "format.error.body.unsupported")
    );

    Ok(())
}

#[test]
fn an_error_format_that_writes_the_code_only_inside_a_text_template_is_refused_by_name()
-> TestResult {
    let format = format_with_error_body(json!({
        "kind": "object",
        "members": [{
            "name": { "kind": "text", "text": "type" },
            "value": {
                "kind": "text",
                "parts": [
                    { "kind": "text", "text": "https://api.example.com/errors/" },
                    { "kind": "slot", "slot": "code", "path": [] },
                ],
            },
        }],
    }))?;

    assert!(
        refuse_format_forms(&format)
            .iter()
            .any(|refusal| refusal.code == "format.error.body.unsupported")
    );

    Ok(())
}

#[test]
fn the_reference_format_has_no_refusal() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;

    for (_, format) in &ir.formats {
        assert_eq!(codes(&refuse_format_forms(format)), Vec::<&str>::new());
    }

    Ok(())
}

fn plan_with_item_body(body: Value) -> TestResult<(PlannedOperation, Vec<Refusal>)> {
    let ir = reference_ir_with("tasks", |document| {
        json_at_mut(document, "/formats/bare/success/item")?["body"] = body;

        Ok(())
    })?;

    plan_of(&ir, "getTask")
}

fn slot(name: &str, path: &[&str]) -> Value {
    json!({ "kind": "slot", "slot": name, "path": path })
}

fn named(name: &str, value: &Value) -> Value {
    json!({ "name": { "kind": "text", "text": name }, "value": value })
}

#[test]
fn reads_a_payload_below_named_members_of_the_item_body() -> TestResult {
    let (planned, refusals) = plan_with_item_body(json!({
        "kind": "object",
        "members": [named("data", &json!({ "kind": "object", "members": [named("task", &slot("payload", &[]))] }))],
    }))?;

    assert_eq!(codes(&refusals), Vec::<&str>::new());
    assert_eq!(
        planned.plan.successes,
        [SuccessPlan::Payload {
            status: 200,
            shape: PayloadShape::Item,
            payload: vec!["data".to_owned(), "task".to_owned()],
        }]
    );

    Ok(())
}

#[test]
fn a_payload_written_twice_or_never_is_an_inconsistent_ir() -> TestResult {
    let (twice, twice_refusals) = plan_with_item_body(json!({
        "kind": "object",
        "members": [named("a", &slot("payload", &[])), named("b", &slot("payload", &[]))],
    }))?;
    let (never, never_refusals) = plan_with_item_body(json!({ "kind": "object", "members": [] }))?;

    assert_eq!(codes(&twice_refusals), ["success.payload.count"]);
    assert!(
        twice_refusals[0]
            .message
            .contains("`$payload` 2 times instead of once")
    );
    assert_eq!(codes(&never_refusals), ["success.payload.count"]);
    assert!(never_refusals[0].message.contains("0 times"));
    assert_eq!(twice.plan.successes, []);
    assert_eq!(never.plan.successes, []);

    Ok(())
}

#[test]
fn a_member_of_the_payload_slot_and_an_array_template_are_refused_by_name() -> TestResult {
    let (_, member) = plan_with_item_body(slot("payload", &["id"]))?;
    let (_, array) = plan_with_item_body(json!({ "kind": "array", "items": [] }))?;

    assert!(
        codes(&member)
            .iter()
            .all(|code| *code == "format.template.unsupported")
    );
    assert!(
        member[0]
            .message
            .starts_with("A member of the slot `$payload` in a success body")
    );
    assert!(
        array[0]
            .message
            .starts_with("An 'array' template in a success body")
    );

    Ok(())
}

#[test]
fn a_template_of_an_unknown_kind_is_refused_as_an_unknown_value() -> TestResult {
    let (_, refusals) = plan_with_item_body(json!({ "kind": "later" }))?;

    assert_eq!(
        codes(&refusals),
        ["ir.value.unknown", "success.payload.count"]
    );
    assert!(refusals[0].message.contains("'later'"));

    Ok(())
}
