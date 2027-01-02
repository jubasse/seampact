//! What the `echo` target writes of the reference contract, and the paths it refuses.

#[path = "../../family-go/tests/familytest/calls_contract.rs"]
mod calls_contract;

use calls_contract::contract_with_every_call;
use seampact_gen_echo::ECHO;
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_target::{ArtefactSet, GenerateRequest, Generated, Generator, TargetFailure};
use seampact_target_testing::{
    TestResult, file_text, operation_mut, reference_ir, reference_ir_with, refusals_of,
};
use serde_json::{Value, json};

const IMPORT_PATH: &str = "example.com/app/internal/generated/tasksdevices";

fn generate(ir: &ContractIr) -> Result<Generated, TargetFailure> {
    let artefacts = ArtefactSet::new(["bootCheck".to_owned(), "accessHooks".to_owned()]);

    Generator::generate(
        &ECHO,
        &GenerateRequest::new(ir)
            .with_mount(Some("/api"))
            .with_artefacts(&artefacts)
            .with_output_namespace(Some(IMPORT_PATH)),
    )
}

#[test]
fn api_go_builds_the_api_and_types_its_middleware_by_the_operation_id() -> TestResult {
    let generated = generate(&reference_ir("tasksDevices")?)?;
    let api = file_text(&generated, "api.go")?;

    for expected in [
        "func New(handlers Handlers, hooks Hooks, options Options) (*API, error) {",
        "type API struct {\n\t*seampactecho.Boundary\n}",
        "func(operation OperationID) []echo.MiddlewareFunc",
        "return middleware(OperationID(operation))",
        "seampact.CheckVersion(\"github.com/jubasse/seampact/go/seampactecho\", seampactecho.Version, ",
        "func newProblems(",
        "seampactecho.New(api, served, settings)",
    ] {
        assert!(api.contains(expected), "no {expected:?} in\n{api}");
    }

    assert!(!api.contains("ClientAddress"), "{api}");

    Ok(())
}

#[test]
fn api_go_binds_every_call_of_the_family_and_embeds_the_boundary() -> TestResult {
    let ir = contract_with_every_call()?;
    let generated = generate(&ir)?;
    let api = file_text(&generated, "api.go")?;

    for expected in [
        "func New(handlers Handlers, hooks Hooks, options Options) (*API, error) {",
        "type API struct {\n\t*seampactecho.Boundary\n}",
        "Register, RegisterGroup, Check and ErrorHandler are those of its boundary.",
        "func(operation OperationID) []echo.MiddlewareFunc",
        "return middleware(OperationID(operation))",
    ] {
        assert!(api.contains(expected), "no {expected:?} in\n{api}");
    }

    assert_eq!(
        api.matches("Operation: ").count(),
        ir.operations.len(),
        "one route per operation in\n{api}"
    );

    Ok(())
}

/// The refusals of `getTask` once the reference contract serves it at `path`, as `code` texts.
fn refused_at(path: &str) -> TestResult<Vec<String>> {
    let ir = reference_ir_with("tasksDevices", |document| {
        let first = document
            .pointer("/operations/0/id")
            .and_then(Value::as_str)
            .ok_or("the api has no operation")?
            .to_owned();

        operation_mut(document, &first)?["path"] = Value::from(path);

        Ok(())
    })?;

    match generate(&ir) {
        Ok(_) => Ok(Vec::new()),
        Err(failure) => Ok(refusals_of(failure)?
            .iter()
            .map(|refusal| refusal.code.as_str().to_owned())
            .collect()),
    }
}

#[test]
fn a_verb_after_a_parameter_and_a_text_starting_with_a_colon_are_served() -> TestResult {
    for path in ["/v1/tasks/{id}:cancel", "/v1/:batch/{id}"] {
        assert_eq!(refused_at(path)?, Vec::<String>::new(), "path {path}");
    }

    Ok(())
}

#[test]
fn another_mixed_segment_is_refused_by_name() -> TestResult {
    for path in [
        "/v1/tasks/{name}.json",
        "/v1/tasks/a{id}",
        "/v1/tasks/{id}:",
        "/v1/tasks/{a}:{b}",
    ] {
        assert_eq!(
            refused_at(path)?,
            ["path.segment.mixed.unsupported"],
            "path {path}"
        );
    }

    Ok(())
}

#[test]
fn a_literal_star_is_refused_by_name() -> TestResult {
    for path in ["/v1/tasks/*", "/v1/a*b/{id}", "/v1/tasks/{id}:*"] {
        assert_eq!(
            refused_at(path)?,
            ["path.segment.literal.unsupported"],
            "path {path}"
        );
    }

    Ok(())
}

#[test]
fn each_refusal_code_of_the_entry_is_listed_in_the_metadata() -> TestResult {
    let ir = reference_ir("tasksDevices")?;
    let options = JsonValue::try_from(json!({
        "catchAll": false,
        "hooks": "vendored",
        "responses": "validate",
        "bodyValidation": "strict",
        "package": "main",
    }))?;
    let artefacts = ArtefactSet::new(["bootCheck".to_owned(), "accessHooks".to_owned()]);
    let request = GenerateRequest::new(&ir)
        .with_options(Some(&options))
        .with_artefacts(&artefacts)
        .with_output_namespace(Some(IMPORT_PATH));
    let failure = Generator::generate(&ECHO, &request)
        .err()
        .ok_or("the entry is accepted")?;
    let shared = Generator::metadata(&ECHO).refusal_codes.shared;
    let refusals = refusals_of(failure)?;

    assert_eq!(refusals.len(), 5, "{refusals:?}");

    for refusal in refusals {
        let code = refusal.code.as_str();

        assert!(
            shared.iter().any(|codes| codes.contains(&code)),
            "{code} is not listed"
        );
    }

    Ok(())
}
