//! What the vue target refuses by name before writing a file: a client that throws its errors,
//! and `itemsOf` over a library with no infinite query.

use seampact_family_fetch_client::{FetchClientOptions, describe_client};
use seampact_gen_vue::VUE;
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactSet, ClientErrorStyle, Descriptor, GenerateRequest, Generator, Link, LinkKind,
    LinkLocation, LinkSet, Refusal,
};
use seampact_target_testing::{TestResult, reference_ir, refusals_of};
use serde_json::json;

fn client_link_of(ir: &ContractIr, error_style: ClientErrorStyle) -> TestResult<Link> {
    let described = describe_client(ir, &FetchClientOptions { error_style })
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
    options: &serde_json::Value,
    artefacts: &[&str],
    error_style: ClientErrorStyle,
) -> TestResult<Vec<Refusal>> {
    let ir = reference_ir("tasks")?;
    let mut links = LinkSet::default();

    links.insert(LinkKind::Client, client_link_of(&ir, error_style)?);

    let artefact_set = ArtefactSet::new(artefacts.iter().map(|id| (*id).to_owned()));
    let raw = JsonValue::try_from(options.clone())?;
    let request = GenerateRequest::new(&ir)
        .with_options(Some(&raw))
        .with_links(&links)
        .with_artefacts(&artefact_set);

    match Generator::generate(&VUE, &request) {
        Ok(_) => Err("the composables were generated".into()),
        Err(failure) => refusals_of(failure),
    }
}

#[test]
fn items_of_with_query_fetch_is_refused_by_name_with_the_libraries_to_choose() -> TestResult {
    let refusals = refusals_of_generation(
        &json!({ "query": "fetch" }),
        &["queries", "composables", "itemsOf"],
        ClientErrorStyle::Result,
    )?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "artefacts.itemsOf.unsupported");
    assert_eq!(refusals[0].member.as_deref(), Some(""));
    assert_eq!(
        refusals[0].fix,
        "Turn 'itemsOf' off, or choose 'query: tanstack' or 'query: pinia-colada'."
    );

    Ok(())
}

#[test]
fn a_client_that_throws_its_errors_is_refused_before_the_plan() -> TestResult {
    let refusals = refusals_of_generation(
        &json!({ "query": "tanstack" }),
        &["queries", "composables"],
        ClientErrorStyle::Throw,
    )?;

    assert_eq!(
        refusals
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect::<Vec<_>>(),
        ["link.client.errorStyle.unsupported"]
    );

    Ok(())
}
