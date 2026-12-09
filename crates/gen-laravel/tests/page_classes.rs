//! The Laravel paginator a handler answers, read from the IR's paging styles: only a style the
//! `@seampact/pack-laravel` pack declares answers it.

use seampact_gen_laravel::LARAVEL;
use seampact_ir::ContractIr;
use seampact_target::{ArtefactSet, GenerateRequest, Generator};
use seampact_target_testing::{TestResult, file_text};
use serde_json::Value;

const PACK_IR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/golden/pack-laravel/tasks.ir.json"
);
const PAGINATOR_USE: &str = "use Illuminate\\Contracts\\Pagination\\LengthAwarePaginator;";

fn tasks_response_after(edit: impl FnOnce(&mut Value)) -> TestResult<String> {
    let mut document: Value = serde_json::from_str(&std::fs::read_to_string(PACK_IR)?)?;

    edit(&mut document);

    let ir = ContractIr::from_json_text(&document.to_string())?;
    let everything = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let generated = Generator::generate(
        &LARAVEL,
        &GenerateRequest::new(&ir)
            .with_artefacts(&everything)
            .with_output_namespace(Some("App\\Tasks")),
    )?;
    let path = generated
        .files
        .iter()
        .map(|file| file.path.as_str())
        .find(|path| path.ends_with("ListTasksResponse200.php"))
        .ok_or("the target wrote no ListTasksResponse200.php")?;

    file_text(&generated, path)
}

#[test]
fn a_paged_list_of_the_laravel_pack_answers_a_length_aware_paginator() -> TestResult {
    let response = tasks_response_after(|_| ())?;

    assert!(response.contains(PAGINATOR_USE), "{response}");

    Ok(())
}

#[test]
fn a_paging_style_named_like_the_pack_s_but_declared_by_the_api_answers_the_generated_page()
-> TestResult {
    let response = tasks_response_after(|document| {
        document["pagings"]["laravelPages"]["origin"]["layer"] = Value::from("api");
    })?;

    assert!(!response.contains(PAGINATOR_USE), "{response}");

    Ok(())
}
