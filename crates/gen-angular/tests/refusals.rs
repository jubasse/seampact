//! What the angular target refuses by name before writing a file: the state options without
//! their service, and the names the service, the `NgRx` actions and the Signal Store features
//! would take twice.

use seampact_family_fetch_client::{FetchClientOptions, describe_client};
use seampact_gen_angular::ANGULAR;
use seampact_ir::{ContractIr, OperationId};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactSet, ClientErrorStyle, Descriptor, GenerateRequest, Generator, Link, LinkKind,
    LinkLocation, LinkSet, Refusal,
};
use seampact_target_testing::{
    TestResult, json_at_mut, operation_index, reference_ir, reference_ir_with, refusals_of,
};
use serde_json::{Value, json};

const BOTH_ARTEFACTS: [&str; 2] = ["queries", "service"];

fn client_link_of(ir: &ContractIr) -> TestResult<Link> {
    let described = describe_client(
        ir,
        &FetchClientOptions {
            error_style: ClientErrorStyle::Result,
        },
    )
    .map_err(|failure| failure.to_string())?;
    let descriptor: Descriptor = described.client.ok_or("the client described nothing")?;

    Ok(Link {
        descriptor,
        location: LinkLocation::Relative {
            path: "../client".to_owned(),
        },
    })
}

fn refusals_of_generation(
    ir: &ContractIr,
    state: Option<&str>,
    artefacts: &[&str],
) -> TestResult<Vec<Refusal>> {
    let mut links = LinkSet::default();

    links.insert(LinkKind::Client, client_link_of(ir)?);

    let artefact_set = ArtefactSet::new(artefacts.iter().map(|id| (*id).to_owned()));
    let options = match state {
        Some(state) => json!({ "query": "fetch", "state": state }),
        None => json!({ "query": "fetch" }),
    };
    let raw = JsonValue::try_from(options)?;
    let request = GenerateRequest::new(ir)
        .with_options(Some(&raw))
        .with_links(&links)
        .with_artefacts(&artefact_set);

    match Generator::generate(&ANGULAR, &request) {
        Ok(_) => Err("the service was generated".into()),
        Err(failure) => refusals_of(failure),
    }
}

fn tasks_with_segments(operation_id: &str, segments: &[&str]) -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        let index = operation_index(document, operation_id)?;

        *json_at_mut(document, &format!("/operations/{index}/name/segments"))? = json!(segments);

        Ok(())
    })
}

#[test]
fn state_without_the_service_artefact_is_refused_by_name() -> TestResult {
    let ir = reference_ir("tasks")?;

    for state in ["ngrx", "ngrx-signals"] {
        let refusals = refusals_of_generation(&ir, Some(state), &["queries"])?;

        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].code, "artefact.service.needed");
        assert_eq!(
            refusals[0].message,
            format!(
                "The option 'state: {state}' needs the 'service' artefact, which the entry turns off: the code it generates calls the service."
            )
        );
    }

    Ok(())
}

#[test]
fn an_operation_named_like_a_service_member_is_refused_by_name() -> TestResult {
    let ir = tasks_with_segments("getTask", &["client"])?;
    let refusals = refusals_of_generation(&ir, None, &BOTH_ARTEFACTS)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "names.collision");
    assert_eq!(
        refusals[0].message,
        "The operation 'getTask' would be the service member 'client', which is the service's own."
    );
    assert_eq!(
        refusals[0].operation.as_ref().map(OperationId::as_str),
        Some("getTask")
    );

    Ok(())
}

#[test]
fn ngrx_signals_refuses_an_operation_whose_store_member_another_feature_adds() -> TestResult {
    let ir = tasks_with_segments("getTask", &["send", "list", "tasks"])?;
    let refusals = refusals_of_generation(&ir, Some("ngrx-signals"), &BOTH_ARTEFACTS)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "names.collision");
    assert!(refusals[0].message.contains("'sendListTasks'"));

    Ok(())
}

#[test]
fn ngrx_refuses_an_operation_whose_action_name_another_outcome_takes() -> TestResult {
    let ir = tasks_with_segments("getTask", &["list", "tasks", "success"])?;
    let refusals = refusals_of_generation(&ir, Some("ngrx"), &BOTH_ARTEFACTS)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "names.collision");
    assert!(
        refusals[0]
            .message
            .contains("the action 'listTasksSuccess'")
    );

    Ok(())
}

#[test]
fn ngrx_refuses_two_resources_whose_action_groups_take_one_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let index = operation_index(document, "getTask")?;

        *json_at_mut(document, &format!("/operations/{index}/resource/type"))? =
            Value::from("Tasks");

        Ok(())
    })?;
    let refusals = refusals_of_generation(&ir, Some("ngrx"), &BOTH_ARTEFACTS)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "names.collision");
    assert!(refusals[0].message.contains("'TasksActions'"));
    assert!(refusals[0].operation.is_some());

    Ok(())
}
