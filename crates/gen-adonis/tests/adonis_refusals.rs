//! The forms the `AdonisJS` target refuses by name, on the reference contract.

use seampact_family_node_server::{FrameworkModuleInput, NodeServerOptions};
use seampact_gen_adonis::ADONIS_FRAMEWORK;
use seampact_ir::{ContractIr, OperationId};
use seampact_target::{ImportSpecifierStyle, Refusal, TargetFailure};
use seampact_target_testing::{TestResult, json_at_mut, operation_index, reference_ir_with};
use serde_json::{Value, json};

const REFERENCE_API: &str = "tasks";
const OPERATION: &str = "getTask";

fn module_refusals(ir: &ContractIr) -> Result<Vec<Refusal>, TargetFailure> {
    let mut refusals = Vec::new();
    let options = NodeServerOptions::default();

    (ADONIS_FRAMEWORK.framework_source)(
        &FrameworkModuleInput {
            ir,
            options: &options,
            import_specifiers: ImportSpecifierStyle::Js,
            docs_module: None,
        },
        &mut refusals,
    )?;

    Ok(refusals)
}

fn with_operation_member(member: &str, value: Value) -> TestResult<ContractIr> {
    reference_ir_with(REFERENCE_API, |document| {
        let index = operation_index(document, OPERATION)?;

        json_at_mut(document, &format!("/operations/{index}"))?[member] = value;

        Ok(())
    })
}

fn codes_of(refusals: &[Refusal]) -> Vec<&str> {
    refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect()
}

#[test]
fn the_reference_contract_is_accepted() -> TestResult {
    let ir = reference_ir_with(REFERENCE_API, |_| Ok(()))?;

    assert_eq!(codes_of(&module_refusals(&ir)?), Vec::<&str>::new());

    Ok(())
}

#[test]
fn a_segment_that_mixes_a_placeholder_with_text_is_refused_at_the_path() -> TestResult {
    let ir = with_operation_member("path", json!("/tasks/{id}:archive"))?;
    let refusals = module_refusals(&ir)?;

    assert_eq!(codes_of(&refusals), ["path.segment.mixed.unsupported"]);
    assert_eq!(
        refusals[0].operation.as_ref().map(OperationId::as_str),
        Some(OPERATION)
    );
    assert!(
        refusals[0]
            .member
            .as_deref()
            .is_some_and(|member| member.ends_with("/path"))
    );

    Ok(())
}

#[test]
fn an_empty_placeholder_counts_as_mixed_where_the_router_would_read_it_as_text() -> TestResult {
    let ir = with_operation_member("path", json!("/tasks/{}"))?;

    assert_eq!(
        codes_of(&module_refusals(&ir)?),
        ["path.segment.mixed.unsupported"]
    );

    Ok(())
}

#[test]
fn two_placeholders_in_one_segment_are_mixed() -> TestResult {
    let ir = with_operation_member("path", json!("/tasks/{id}{other}"))?;

    assert_eq!(
        codes_of(&module_refusals(&ir)?),
        ["path.segment.mixed.unsupported"]
    );

    Ok(())
}

fn opaque_type() -> Value {
    json!({
        "kind": "opaque",
        "origin": { "layer": "api", "pointer": "/schemas/PaymentEvent/properties/data" },
        "reason": "Any value."
    })
}

fn with_body_schema(schema: Value) -> TestResult<ContractIr> {
    reference_ir_with(REFERENCE_API, |document| {
        let index = operation_index(document, "createTask")?;

        json_at_mut(document, &format!("/operations/{index}/input"))?["schema"] = schema;

        Ok(())
    })
}

#[test]
fn a_body_that_is_not_an_object_map_or_array_is_refused_at_its_schema() -> TestResult {
    let ir = with_body_schema(opaque_type())?;
    let refusals = module_refusals(&ir)?;

    assert_eq!(codes_of(&refusals), ["input.body.topLevel.unsupported"]);
    assert!(
        refusals[0]
            .member
            .as_deref()
            .is_some_and(|member| member.ends_with("/input/schema"))
    );

    Ok(())
}

#[test]
fn an_array_body_is_accepted() -> TestResult {
    let ir = with_body_schema(json!({ "kind": "array", "items": opaque_type() }))?;

    assert_eq!(codes_of(&module_refusals(&ir)?), Vec::<&str>::new());

    Ok(())
}

#[test]
fn a_body_that_names_a_schema_the_ir_lacks_is_refused() -> TestResult {
    let ir = with_body_schema(json!({ "kind": "ref", "schema": "NoSuchSchema" }))?;

    assert_eq!(
        codes_of(&module_refusals(&ir)?),
        ["input.body.topLevel.unsupported"]
    );

    Ok(())
}

#[test]
fn an_operation_id_with_a_comment_end_cannot_close_a_controller_comment() -> TestResult {
    let ir = reference_ir_with(REFERENCE_API, |document| {
        let index = operation_index(document, OPERATION)?;

        *json_at_mut(document, &format!("/operations/{index}/id"))? =
            json!("getTask*/ alert(1); /*");

        Ok(())
    })?;
    let options = NodeServerOptions::default();
    let mut refusals = Vec::new();
    let source = (ADONIS_FRAMEWORK.framework_source)(
        &FrameworkModuleInput {
            ir: &ir,
            options: &options,
            import_specifiers: ImportSpecifierStyle::Js,
            docs_module: None,
        },
        &mut refusals,
    )
    .map_err(|failure| failure.to_string())?;

    for line in source.lines().filter(|line| line.starts_with("/**")) {
        assert!(
            line.matches("*/").count() == 1 && line.ends_with("*/"),
            "{line}"
        );
    }

    Ok(())
}
