//! What a Go target reads of its entry: the names of the code, the package and its place.

use seampact_family_go::{go_names, identifier_options, package_name, refuse_skipped_output_path};
use seampact_json::{JsonObject, JsonValue};
use seampact_plan::server_forms::Refusals;
use seampact_target::TargetId;
use seampact_target_testing::{
    TestResult, add_object, property, reference_ir, reference_ir_with, text,
};
use serde_json::{Value, json};

fn refusals() -> Refusals {
    Refusals::new(TargetId::new("echo"))
}

fn options(written: Value) -> TestResult<JsonObject> {
    let value: JsonValue = serde_json::from_value(written)?;

    Ok(value
        .as_object()
        .cloned()
        .ok_or("the options are no object")?)
}

/// Each refusal as `code at member`.
fn places(refusals: Refusals) -> Vec<String> {
    refusals
        .into_refusals()
        .into_iter()
        .map(|refusal| format!("{} at {}", refusal.code, refusal.member.unwrap_or_default()))
        .collect()
}

#[test]
fn the_suffixes_and_the_escape_rename_what_go_writes() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        add_object(
            document,
            "Note",
            &["note"],
            &[property("error", &text(), &json!({}))],
        )
    })?;
    let mut refused = refusals();
    let naming = identifier_options(
        &options(json!({
            "suffixes": { "input": "request" },
            "escape": { "position": "prefix", "text": "The" },
        }))?,
        &mut refused,
    );

    let names = go_names(&ir, &naming, &mut refused)?;

    assert_eq!(places(refused), [""; 0]);

    let input = names.operations.get("createTask").map(|each| &each.input);
    let member = names
        .fields
        .get("Note")
        .and_then(|fields| fields.get("error"));

    assert_eq!(input.map(String::as_str), Some("CreateTaskRequest"));
    assert_eq!(member.map(String::as_str), Some("TheError"));

    Ok(())
}

#[test]
fn a_naming_option_go_cannot_take_is_refused() -> TestResult {
    for (written, place) in [
        (json!({ "suffixes": "request" }), "/suffixes"),
        (json!({ "suffixes": { "schema": "dto" } }), "/suffixes"),
        (json!({ "suffixes": { "input": "Dto" } }), "/suffixes"),
        (
            json!({ "escape": { "position": "around", "text": "_" } }),
            "/escape",
        ),
        (
            json!({ "escape": { "position": "suffix", "text": "-" } }),
            "/escape",
        ),
        (
            json!({ "escape": { "position": "prefix", "text": "x" } }),
            "/escape",
        ),
    ] {
        let mut refused = refusals();

        identifier_options(&options(written.clone())?, &mut refused);

        assert_eq!(
            places(refused),
            [format!("options.invalid at {place}")],
            "{written}"
        );
    }

    Ok(())
}

#[test]
fn the_package_is_named_after_the_api_unless_the_option_renames_it() -> TestResult {
    let ir = reference_ir("tasksService")?;

    for (written, name) in [
        (json!({}), "tasksservice"),
        (json!({ "package": "tasks_v2" }), "tasks_v2"),
    ] {
        let mut refused = refusals();
        let found = package_name(&ir, &options(written)?, &mut refused)?;

        assert_eq!(found.as_deref(), Some(name));
        assert_eq!(places(refused), [""; 0]);
    }

    for (package, code) in [
        (json!("func"), "package.name.unsupported"),
        (json!("main"), "package.name.unsupported"),
        (json!("_"), "package.name.unsupported"),
        (json!("2tasks"), "package.name.unsupported"),
        (json!("my-tasks"), "package.name.unsupported"),
        (json!(3), "options.invalid"),
    ] {
        let mut refused = refusals();
        let found = package_name(&ir, &options(json!({ "package": package }))?, &mut refused)?;

        assert_eq!(found, None, "{package}");
        assert_eq!(
            places(refused),
            [format!("{code} at /package")],
            "{package}"
        );
    }

    Ok(())
}

#[test]
fn an_output_path_the_go_command_skips_is_refused() {
    for path in [
        "internal/generated/server",
        "./internal/gen_server",
        "../shared",
    ] {
        assert!(!refuse_skipped_output_path(path, &mut refusals()), "{path}");
    }

    for path in [
        "src/__generated__/server",
        ".cache/server",
        "testdata/server",
        "internal/vendor",
    ] {
        let mut refused = refusals();

        assert!(refuse_skipped_output_path(path, &mut refused), "{path}");
        assert_eq!(places(refused), ["out.package.unsupported at /out"]);
    }
}
