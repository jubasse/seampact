//! What the `echo` target writes of the reference contract, and the paths it refuses.

#[path = "../../family-go/tests/familytest/calls_contract.rs"]
mod calls_contract;

use calls_contract::contract_with_every_call;
use seampact_gen_echo::ECHO;
use seampact_ir::ContractIr;
use seampact_json::{JsonObject, JsonValue};
use seampact_target::{ArtefactSet, GenerateRequest, Generated, Generator, TargetFailure};
use seampact_target_testing::{
    CommittedGoFiles, TestResult, file_text, operation_mut, reference_api_names, reference_ir,
    reference_ir_with, refusals_of,
};
use serde_json::{Value, json};

const IMPORT_PATH: &str = "example.com/app/internal/generated/tasksdevices";

const ECHOTEST: CommittedGoFiles = CommittedGoFiles {
    directory: concat!(env!("CARGO_MANIFEST_DIR"), "/../../go/echotest/generated"),
    update_variable: "UPDATE_GO_ECHOTEST",
    writer_crate: "gen-echo",
};
const ECHOTEST_IMPORT_PATH: &str = "github.com/jubasse/seampact/go/echotest/generated";

/// The reference apis served whole; the tests of `seampact-family-go` hold why the others are refused.
const SERVED: [&str; 4] = [
    "tasksDevices",
    "tasksOptionalAuth",
    "tasksPaging",
    "tasksResponses",
];

fn generate(ir: &ContractIr) -> Result<Generated, TargetFailure> {
    generate_at(ir, IMPORT_PATH, &JsonValue::Object(JsonObject::default()))
}

/// Where the entries of these tests write, below their module.
const OUTPUT_PATH: &str = "internal/generated";

fn generate_at(
    ir: &ContractIr,
    import_path: &str,
    options: &JsonValue,
) -> Result<Generated, TargetFailure> {
    let artefacts = ArtefactSet::new(["bootCheck".to_owned(), "accessHooks".to_owned()]);

    Generator::generate(
        &ECHO,
        &GenerateRequest::new(ir)
            .with_mount(Some("/api"))
            .with_options(Some(options))
            .with_artefacts(&artefacts)
            .with_output_namespace(Some(import_path))
            .with_output_path_below_module(Some(OUTPUT_PATH)),
    )
}

/// Holds the package committed below `directory` of `go/echotest/generated` to the one written for `ir`.
fn assert_committed_package(
    ir: &ContractIr,
    directory: &str,
    options: &JsonValue,
) -> Result<(), Box<dyn std::error::Error>> {
    let import_path = format!("{ECHOTEST_IMPORT_PATH}/{directory}");

    for file in generate_at(ir, &import_path, options)?.files {
        ECHOTEST.assert_committed(&format!("{directory}/{}", file.path), &file.contents)?;
    }

    Ok(())
}

#[test]
fn the_committed_reference_packages_are_those_of_the_apis_served_whole() -> TestResult {
    let mut served = Vec::new();

    for api in reference_api_names()? {
        let ir = reference_ir(&api)?;

        match generate(&ir) {
            Ok(_) => {}
            Err(TargetFailure::Refused(_)) => continue,
            Err(failure) => return Err(failure.into()),
        }

        assert_committed_package(
            &ir,
            &format!("reference/{}", api.to_lowercase()),
            &JsonValue::Object(JsonObject::default()),
        )?;
        served.push(api);
    }

    assert_eq!(served, SERVED);

    Ok(())
}

#[test]
fn the_committed_package_of_the_contract_with_every_call_is_the_written_one() -> TestResult {
    let options = JsonValue::try_from(json!({ "package": "calls" }))?;

    assert_committed_package(&contract_with_every_call()?, "calls", &options)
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
        .with_output_namespace(Some(IMPORT_PATH))
        .with_output_path_below_module(Some(OUTPUT_PATH));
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

#[test]
fn an_output_directory_the_go_command_skips_is_refused() -> TestResult<()> {
    let ir = reference_ir("tasksDevices")?;
    let artefacts = ArtefactSet::new(["bootCheck".to_owned(), "accessHooks".to_owned()]);
    let request = GenerateRequest::new(&ir)
        .with_artefacts(&artefacts)
        .with_output_namespace(Some(IMPORT_PATH))
        .with_output_path_below_module(Some("internal/testdata/tasks"));
    let failure = Generator::generate(&ECHO, &request)
        .err()
        .ok_or("the directory is accepted")?;
    let [refusal] = <[_; 1]>::try_from(refusals_of(failure)?)
        .map_err(|refusals| format!("one refusal: {refusals:?}"))?;

    assert_eq!(refusal.code.as_str(), "out.package.unsupported");
    assert!(refusal.message.contains("'testdata'"), "{refusal:?}");

    Ok(())
}
