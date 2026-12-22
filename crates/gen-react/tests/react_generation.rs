//! What the react target refuses by name and the files it writes, over the reference api.

use seampact_gen_react::REACT;
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_target::ImportSpecifierStyle;
use seampact_target::{
    ArtefactSet, GenerateRequest, Generated, Generator, Link, LinkKind, LinkSet, TargetFailure,
};
use seampact_target_testing::{TestResult, client_link, file_text, reference_ir, refusals_of};
use serde_json::{Value, json};

const DEFAULT_ARTEFACTS: [&str; 2] = ["queries", "hooks"];

fn generate(
    ir: &ContractIr,
    options: &Value,
    error_style: &str,
    artefacts: &[&str],
) -> TestResult<Result<Generated, TargetFailure>> {
    generate_over(
        ir,
        options,
        client_link(ir, error_style, |operation| {
            Ok(operation.id.as_str().to_owned())
        })?,
        artefacts,
    )
}

fn generate_over(
    ir: &ContractIr,
    options: &Value,
    link: Link,
    artefacts: &[&str],
) -> TestResult<Result<Generated, TargetFailure>> {
    let mut links = LinkSet::default();

    links.insert(LinkKind::Client, link);

    let artefacts = ArtefactSet::new(artefacts.iter().map(|id| (*id).to_owned()));
    let raw_options = JsonValue::try_from(options.clone())?;
    let request = GenerateRequest::new(ir)
        .with_options(Some(&raw_options))
        .with_links(&links)
        .with_artefacts(&artefacts);

    Ok(Generator::generate(&REACT, &request))
}

fn refusal_codes(
    options: &Value,
    error_style: &str,
    artefacts: &[&str],
) -> TestResult<Vec<String>> {
    let ir = reference_ir("tasks")?;

    match generate(&ir, options, error_style, artefacts)? {
        Ok(_) => Err("the files were generated".into()),
        Err(failure) => Ok(refusals_of(failure)?
            .into_iter()
            .map(|refusal| refusal.code)
            .collect()),
    }
}

fn sorted_paths(options: &Value, artefacts: &[&str]) -> TestResult<Vec<String>> {
    let ir = reference_ir("tasks")?;
    let generated =
        generate(&ir, options, "result", artefacts)?.map_err(|failure| failure.to_string())?;
    let mut paths: Vec<String> = generated.files.into_iter().map(|file| file.path).collect();

    paths.sort();

    Ok(paths)
}

#[test]
fn swr_and_rtk_query_refuse_stale_time_contract_and_rtk_query_keys_root_by_name() -> TestResult {
    assert_eq!(
        refusal_codes(
            &json!({ "query": "swr", "staleTime": "contract" }),
            "result",
            &DEFAULT_ARTEFACTS
        )?,
        ["options.staleTime.unsupported"]
    );
    assert_eq!(
        refusal_codes(
            &json!({ "query": "rtk", "staleTime": "contract", "keys": { "root": "app" } }),
            "result",
            &DEFAULT_ARTEFACTS
        )?,
        [
            "options.staleTime.unsupported",
            "options.keys.root.unsupported"
        ]
    );

    Ok(())
}

#[test]
fn errors_data_over_a_throwing_client_is_refused_by_name_as_a_throwing_client_is() -> TestResult {
    assert_eq!(
        refusal_codes(
            &json!({ "query": "tanstack", "errors": "data" }),
            "throw",
            &DEFAULT_ARTEFACTS
        )?,
        ["options.errors.unsupported"]
    );
    assert_eq!(
        refusal_codes(&json!({ "query": "tanstack" }), "throw", &DEFAULT_ARTEFACTS)?,
        ["link.client.errorStyle.unsupported"]
    );

    Ok(())
}

#[test]
fn each_library_writes_its_modules_beside_the_runtime_and_an_index() -> TestResult {
    let modules = ["hooks.ts", "index.ts", "queries.ts", "query-runtime.ts"];

    for library in ["tanstack", "swr", "fetch"] {
        assert_eq!(
            sorted_paths(&json!({ "query": library }), &DEFAULT_ARTEFACTS)?,
            modules
        );
    }

    assert_eq!(
        sorted_paths(&json!({ "query": "rtk" }), &DEFAULT_ARTEFACTS)?,
        ["api.ts", "index.ts", "query-runtime.ts"]
    );

    Ok(())
}

#[test]
fn plain_fetch_refuses_items_of_by_name_as_it_has_no_infinite_query() -> TestResult {
    assert_eq!(
        refusal_codes(
            &json!({ "query": "fetch" }),
            "result",
            &["queries", "hooks", "itemsOf"]
        )?,
        ["artefacts.itemsOf.unsupported"]
    );

    Ok(())
}

#[test]
fn without_hooks_and_items_of_the_index_re_exports_the_queries_and_the_runtime_types_only()
-> TestResult {
    let ir = reference_ir("tasks")?;
    let generated = generate(&ir, &json!({ "query": "tanstack" }), "result", &["queries"])?
        .map_err(|failure| failure.to_string())?;
    let index = file_text(&generated, "index.ts")?;

    assert!(!index.contains("hooks"));
    assert!(!index.contains("export {}"));

    Ok(())
}

#[test]
fn queries_off_writes_no_file() -> TestResult {
    let ir = reference_ir("tasks")?;
    let generated = generate(&ir, &json!({ "query": "tanstack" }), "result", &[])?
        .map_err(|failure| failure.to_string())?;

    assert_eq!(generated.files.len(), 0);

    Ok(())
}

#[test]
fn use_client_directive_starts_the_hooks_module_unless_it_is_off() -> TestResult {
    let ir = reference_ir("tasks")?;
    let on = generate(
        &ir,
        &json!({ "query": "tanstack" }),
        "result",
        &DEFAULT_ARTEFACTS,
    )?
    .map_err(|failure| failure.to_string())?;
    let off = generate(
        &ir,
        &json!({ "query": "tanstack", "useClientDirective": "off" }),
        "result",
        &DEFAULT_ARTEFACTS,
    )?
    .map_err(|failure| failure.to_string())?;

    assert!(file_text(&on, "hooks.ts")?.starts_with("\"use client\";\n\n"));
    assert!(!file_text(&off, "hooks.ts")?.contains("use client"));
    assert!(!file_text(&on, "queries.ts")?.contains("use client"));

    Ok(())
}

#[test]
fn an_infinite_query_whose_pages_endpoint_is_another_operations_is_refused_with_rtk_query()
-> TestResult {
    let ir = reference_ir("tasks")?;
    let link = client_link(&ir, "result", |operation| {
        Ok(match operation.id.as_str() {
            "payments" => "listTasksPages".to_owned(),
            id => id.to_owned(),
        })
    })?;
    let generated = generate_over(&ir, &json!({ "query": "rtk" }), link, &DEFAULT_ARTEFACTS)?;
    let Err(failure) = generated else {
        return Err("the api module was generated".into());
    };
    let refusals = refusals_of(failure)?;

    assert_eq!(
        refusals
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect::<Vec<_>>(),
        ["names.collision"]
    );
    assert_eq!(
        refusals[0].message,
        "The RTK Query endpoint 'listTasksPages', the infinite query of the operation 'listTasks', is already the endpoint of another operation."
    );

    Ok(())
}

#[test]
fn every_relative_import_is_extensionless_when_the_entry_asks_for_it() -> TestResult {
    let ir = reference_ir("tasks")?;
    let mut links = LinkSet::default();
    let link = client_link(&ir, "result", |operation| {
        Ok(operation.id.as_str().to_owned())
    })?;

    links.insert(LinkKind::Client, link);

    let artefacts = ArtefactSet::new(DEFAULT_ARTEFACTS.map(str::to_owned));

    for library in ["tanstack", "rtk"] {
        let options = JsonValue::try_from(json!({ "query": library }))?;
        let request = GenerateRequest::new(&ir)
            .with_options(Some(&options))
            .with_links(&links)
            .with_artefacts(&artefacts)
            .with_import_specifiers(Some(ImportSpecifierStyle::Extensionless));
        let generated =
            Generator::generate(&REACT, &request).map_err(|failure| failure.to_string())?;

        for file in &generated.files {
            assert!(!file.contents.contains(".js\""), "{library} {}", file.path);
        }
    }

    Ok(())
}
