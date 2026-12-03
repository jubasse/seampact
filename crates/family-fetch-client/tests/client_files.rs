//! The files the client targets write, and what they refuse before writing.

use seampact_family_fetch_client::AXIOS;
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactSet, GenerateRequest, Generated, Generator, Link, LinkKind, LinkSet, Refusal,
    TargetFailure,
};
use seampact_target_testing::{
    TestResult, file_text, json_at_mut, json_items_at_mut, operation_index, reference_ir_with,
    refusals_of,
};
use serde_json::{Value, json};

const CLIENT_ARTEFACT_ID: &str = "client";

fn reference(module: &str, export: &str) -> Value {
    json!({ "module": module, "export": export })
}

fn types_link(ir: &ContractIr, without: Option<&str>) -> TestResult<Link> {
    let operations: serde_json::Map<String, Value> = ir
        .operations
        .iter()
        .filter(|operation| Some(operation.id.as_str()) != without)
        .map(|operation| {
            let id = operation.id.as_str();

            (
                id.to_owned(),
                json!({
                    "input": reference("operations/input", &format!("{id}Input")),
                    "output": reference("operations/output", &format!("{id}Output")),
                    "errors": reference("operations/errors", &format!("{id}Errors")),
                }),
            )
        })
        .collect();

    Ok(serde_json::from_value(json!({
        "descriptor": {
            "kind": "types",
            "style": "typescript",
            "schemas": {},
            "operations": operations,
        },
        "location": { "kind": "relative", "path": "types" },
    }))?)
}

fn generate_with(
    ir: &ContractIr,
    options: Option<&JsonValue>,
    without: Option<&str>,
    artefacts: &[&str],
) -> TestResult<Result<Generated, TargetFailure>> {
    let mut links = LinkSet::default();

    links.insert(LinkKind::Types, types_link(ir, without)?);

    let artefacts = ArtefactSet::new(artefacts.iter().map(|name| (*name).to_owned()));
    let request = GenerateRequest::new(ir)
        .with_options(options)
        .with_links(&links)
        .with_artefacts(&artefacts);

    Ok(Generator::generate(&AXIOS, &request))
}

fn generate(ir: &ContractIr) -> TestResult<Generated> {
    Ok(generate_with(ir, None, None, &[CLIENT_ARTEFACT_ID])??)
}

fn refusals_of_generation(ir: &ContractIr) -> TestResult<Vec<Refusal>> {
    match generate_with(ir, None, None, &[CLIENT_ARTEFACT_ID])? {
        Ok(_) => Err("the client was generated".into()),
        Err(failure) => refusals_of(failure),
    }
}

fn codes(refusals: &[Refusal]) -> Vec<&str> {
    refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect()
}

#[test]
fn writes_the_runtime_the_client_the_index_and_the_axios_adapter() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let generated = generate(&ir)?;
    let paths: Vec<&str> = generated
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();

    assert_eq!(paths, ["runtime.ts", "client.ts", "index.ts", "axios.ts"]);
    assert!(
        file_text(&generated, "index.ts")?
            .ends_with("export { fetchOfAxios } from \"./axios.js\";\n")
    );
    assert!(file_text(&generated, "index.ts")?.starts_with("export * from \"./client.js\";\n"));

    Ok(())
}

#[test]
fn the_client_module_imports_each_types_module_once_in_name_order_and_only_the_runtime_it_uses()
-> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let client = file_text(&generate(&ir)?, "client.ts")?;
    let lines: Vec<&str> = client.lines().collect();

    assert_eq!(
        &lines[..4],
        [
            "import type * as operationsErrorsTypes from \"./types/operations/errors.js\";",
            "import type * as operationsInputTypes from \"./types/operations/input.js\";",
            "import type * as operationsOutputTypes from \"./types/operations/output.js\";",
            "import { callOperation, checkClientConfig, type CallArguments, type CallOptions, type CallResult, type ClientConfig, type ClientInput, type NotModifiedResult, type OperationPlan, type PagedOutput, type ReplayFlag, type SuccessResult } from \"./runtime.js\";",
        ]
    );

    Ok(())
}

#[test]
fn the_throw_style_writes_the_contract_error_union_and_calls_the_throwing_runtime() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let options = JsonValue::object([("errorStyle", JsonValue::text("throw"))]);
    let generated = generate_with(&ir, Some(&options), None, &[CLIENT_ARTEFACT_ID])??;
    let client = file_text(&generated, "client.ts")?;

    assert!(client.contains("export type ClientContractError = ContractError<\"archiveTask\", ErrorResult<operationsErrorsTypes.archiveTaskErrors> | UnexpectedResult>"));
    assert!(client.contains("export function isClientContractError("));
    assert!(client.contains("archiveTask: (...args) => callOperationOrThrow(\"archiveTask\", config, plans[\"archiveTask\"], ...args),"));
    assert!(client.contains(
        " A declared error or an unexpected answer is thrown as a `ClientContractError`."
    ));

    Ok(())
}

#[test]
fn the_plan_of_each_operation_is_written_as_json_with_its_strings_escaped() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let index = operation_index(document, "getTask")?;

        json_at_mut(document, &format!("/operations/{index}"))?["path"] =
            json!("/tasks/\"quoted\"\u{2028}/{id}");

        Ok(())
    })?;
    let client = file_text(&generate(&ir)?, "client.ts")?;

    assert!(client.contains("\"path\":\"/tasks/\\\"quoted\\\"\u{2028}/{id}\""));
    assert!(client.contains("/** `GET /tasks/\"quoted\"\u{2028}/{id}` */"));

    Ok(())
}

#[test]
fn a_comment_end_in_a_route_is_escaped_in_its_doc_comment() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let index = operation_index(document, "getTask")?;

        json_at_mut(document, &format!("/operations/{index}"))?["path"] = json!("/a*/b");

        Ok(())
    })?;
    let client = file_text(&generate(&ir)?, "client.ts")?;

    assert!(client.contains("/** `GET /a*\\/b` */"));

    Ok(())
}

#[test]
fn without_the_client_artefact_it_writes_nothing() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let generated = generate_with(&ir, None, None, &[])??;

    assert_eq!(generated.files, []);

    Ok(())
}

#[test]
fn absolute_urls_are_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasksAbsoluteUrls", |_| Ok(()))?;
    let refusals = refusals_of_generation(&ir)?;

    assert_eq!(codes(&refusals), ["wire.urls.absolute.unsupported"]);
    assert_eq!(refusals[0].member.as_deref(), Some("/api/wire/urls"));

    Ok(())
}

#[test]
fn an_operation_format_the_ir_does_not_declare_is_refused_once() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        for operation in json_items_at_mut(document, "/operations")? {
            operation["format"] = json!("nowhere");
        }

        Ok(())
    })?;
    let refusals = refusals_of_generation(&ir)?;
    let unresolved: Vec<&Refusal> = refusals
        .iter()
        .filter(|refusal| refusal.code == "format.unresolved")
        .collect();

    assert_eq!(unresolved.len(), 1);
    assert_eq!(unresolved[0].member.as_deref(), Some("/formats/nowhere"));

    Ok(())
}

#[test]
fn an_operation_without_types_in_the_link_is_refused_beside_the_plan_refusals() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let failure = generate_with(&ir, None, Some("getTask"), &[CLIENT_ARTEFACT_ID])?
        .err()
        .ok_or("the client was generated")?;
    let refusals = refusals_of(failure)?;

    assert_eq!(codes(&refusals), ["link.types.operation.missing"]);
    assert_eq!(refusals[0].member.as_deref(), Some("/operations/7"));
    assert_eq!(
        refusals[0].message,
        "The types link has no types for this operation in operation 'getTask' at /operations/7."
    );

    Ok(())
}

#[test]
fn the_refusals_of_every_form_come_at_once_without_repeats() -> TestResult {
    let ir = reference_ir_with("tasksResponses", |document| {
        json_at_mut(document, "/api/wire")?["urls"] = json!("absolute");

        Ok(())
    })?;
    let refusals = refusals_of_generation(&ir)?;

    assert!(codes(&refusals).contains(&"wire.urls.absolute.unsupported"));
    assert!(codes(&refusals).contains(&"deprecated.unsupported"));

    Ok(())
}
