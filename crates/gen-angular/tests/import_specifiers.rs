//! The import literals of the angular modules: a hostile link path, and the specifier style.

use seampact_family_fetch_client::client_method_name;
use seampact_gen_angular::ANGULAR;
use seampact_json::JsonValue;
use seampact_target::ImportSpecifierStyle;
use seampact_target::{
    ArtefactSet, ClientErrorStyle, GenerateRequest, Generator, LinkKind, LinkLocation, LinkSet,
};
use seampact_target_testing::{TestResult, client_link, reference_ir};
use serde_json::json;

const HOSTILE_PATH: &str = "../a\"; x(); //";

#[test]
fn a_client_link_path_with_a_quote_cannot_end_an_import_literal() -> TestResult {
    let ir = reference_ir("tasks")?;
    let mut link = client_link(&ir, ClientErrorStyle::Result.as_str(), |operation| {
        client_method_name(operation).map_err(|failure| failure.to_string().into())
    })?;

    link.location = LinkLocation::Relative {
        path: HOSTILE_PATH.to_owned(),
    };

    let mut links = LinkSet::default();

    links.insert(LinkKind::Client, link);

    let artefacts = ArtefactSet::new(["queries", "service"].map(str::to_owned));
    let options = JsonValue::try_from(json!({ "query": "fetch" }))?;
    let request = GenerateRequest::new(&ir)
        .with_options(Some(&options))
        .with_links(&links)
        .with_artefacts(&artefacts);
    let generated =
        Generator::generate(&ANGULAR, &request).map_err(|failure| failure.to_string())?;
    let texts: Vec<&str> = generated
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect();

    assert!(
        texts
            .iter()
            .any(|text| text.contains("a\\\"; x(); /index.js\""))
    );
    assert!(texts.iter().all(|text| !text.contains("a\"; x(); /")));

    Ok(())
}

#[test]
fn every_relative_import_is_extensionless_when_the_entry_asks_for_it() -> TestResult {
    let ir = reference_ir("tasks")?;
    let link = client_link(&ir, ClientErrorStyle::Result.as_str(), |operation| {
        client_method_name(operation).map_err(|failure| failure.to_string().into())
    })?;
    let mut links = LinkSet::default();

    links.insert(LinkKind::Client, link);

    let artefacts = ArtefactSet::new(["queries", "service"].map(str::to_owned));

    for state in ["ngrx", "ngrx-signals"] {
        let options = JsonValue::try_from(json!({ "query": "fetch", "state": state }))?;
        let request = GenerateRequest::new(&ir)
            .with_options(Some(&options))
            .with_links(&links)
            .with_artefacts(&artefacts)
            .with_import_specifiers(Some(ImportSpecifierStyle::Extensionless));
        let generated =
            Generator::generate(&ANGULAR, &request).map_err(|failure| failure.to_string())?;

        for file in &generated.files {
            assert!(!file.contents.contains(".js\""), "{state} {}", file.path);
        }
    }

    Ok(())
}
