//! What the msw target refuses by name before writing a file.

use seampact_gen_msw::MSW;
use seampact_ir::ContractIr;
use seampact_target::{ArtefactSet, GenerateRequest, Generator, Link, LinkKind, LinkSet, Refusal};
use seampact_target_testing::{
    TestResult, json_at_mut, reference_ir, reference_ir_with, refusals_of,
};
use serde_json::{Value, json};

const HANDLERS_ARTEFACT_ID: &str = "handlers";
const PACK_LARAVEL_IR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/golden/pack-laravel/tasks.ir.json"
);

fn reference(module: &str, export: &str) -> Value {
    json!({ "module": module, "export": export })
}

fn types_link(ir: &ContractIr) -> TestResult<Link> {
    let operations: serde_json::Map<String, Value> = ir
        .operations
        .iter()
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

fn refusals_of_generation(ir: &ContractIr) -> TestResult<Vec<Refusal>> {
    let mut links = LinkSet::default();

    links.insert(LinkKind::Types, types_link(ir)?);

    let artefacts = ArtefactSet::new([HANDLERS_ARTEFACT_ID.to_owned()]);
    let request = GenerateRequest::new(ir)
        .with_links(&links)
        .with_artefacts(&artefacts);

    match Generator::generate(&MSW, &request) {
        Ok(_) => Err("the mocks were generated".into()),
        Err(failure) => refusals_of(failure),
    }
}

fn code_and_member(refusals: &[Refusal]) -> Vec<String> {
    refusals
        .iter()
        .map(|refusal| {
            format!(
                "{} {}",
                refusal.code,
                refusal.member.as_deref().unwrap_or_default()
            )
        })
        .collect()
}

#[test]
fn an_operation_named_like_the_list_of_default_handlers_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        *json_at_mut(document, "/operations/0/name/segments")? = json!(["handlers"]);

        Ok(())
    })?;

    let refusals = refusals_of_generation(&ir)?;

    assert_eq!(
        refusals
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect::<Vec<_>>(),
        ["names.collision"]
    );

    Ok(())
}

#[test]
fn a_page_style_whose_facts_the_server_computes_is_refused_by_name_at_each_member_the_mock_cannot_fill()
-> TestResult {
    let ir = ContractIr::from_json_text(&std::fs::read_to_string(PACK_LARAVEL_IR)?)?;
    let envelope = "/pagings/laravelPages/response/body/members";
    let mut expected = vec!["mock.page.fact.unsupported /operations/10/paging".to_owned()];

    expected.extend((0..4).map(|member| {
        format!("mock.envelope.member.unsupported {envelope}/1/value/members/{member}/value")
    }));
    expected.extend((0..6).map(|member| {
        format!("mock.envelope.member.unsupported {envelope}/2/value/members/{member}/value")
    }));
    expected.push("mock.page.fact.unsupported /operations/11/paging".to_owned());

    assert_eq!(code_and_member(&refusals_of_generation(&ir)?), expected);

    Ok(())
}

#[test]
fn an_identity_header_written_on_a_response_is_refused_by_name_at_its_declaration() -> TestResult {
    let ir = reference_ir_with("tasksService", |document| {
        let headers = json_at_mut(document, "/headers")?
            .as_object_mut()
            .ok_or("/headers is no object")?;

        headers.insert(
            "rightsVersion".to_owned(),
            json!({
                "id": "rightsVersion",
                "semantic": "versionToken",
                "response": "X-Rights-Version",
                "request": "If-Rights-Version",
                "origin": { "layer": "shared", "pointer": "/headers/rightsVersion" },
            }),
        );
        *json_at_mut(document, "/identities/service/headers")? = json!([{
            "header": "rightsVersion",
            "for": "writes",
            "required": false,
            "origin": { "layer": "shared", "pointer": "/identities/service/headers/rightsVersion" },
        }]);

        Ok(())
    })?;
    let refusals = refusals_of_generation(&ir)?;

    assert_eq!(
        code_and_member(&refusals),
        ["identity.response.header.unsupported /headers/rightsVersion"]
    );
    assert_eq!(
        refusals
            .first()
            .and_then(|refusal| refusal.operation.as_ref())
            .map(seampact_ir::OperationId::as_str),
        Some("getTask")
    );

    Ok(())
}

#[test]
fn options_naming_validate_requests_are_refused_before_any_file() -> TestResult {
    let ir = reference_ir("tasks")?;
    let mut links = LinkSet::default();

    links.insert(LinkKind::Types, types_link(&ir)?);

    let artefacts = ArtefactSet::new([HANDLERS_ARTEFACT_ID.to_owned()]);
    let options = seampact_json::JsonValue::object([(
        "validateRequests",
        seampact_json::JsonValue::Bool(true),
    )]);
    let request = GenerateRequest::new(&ir)
        .with_options(Some(&options))
        .with_links(&links)
        .with_artefacts(&artefacts);
    let Err(failure) = Generator::generate(&MSW, &request) else {
        return Err("the mocks were generated".into());
    };

    assert_eq!(
        code_and_member(&refusals_of(failure)?),
        ["options.validateRequests.unsupported /validateRequests"]
    );

    Ok(())
}
