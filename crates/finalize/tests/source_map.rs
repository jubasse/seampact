//! The side table of an IR: the origins it leaves out, and the ones it refuses.

mod support;

use indexmap::IndexMap;
use seampact_authoring::RawApi;
use seampact_finalize::{
    FinalizeContext, PackFileParts, PackFiles, finalize_assert_source_map, finalize_source_map,
};
use seampact_ir::SourceMap;
use seampact_json::JsonObject;
use serde_json::{Value, json};

/// A workspace with no pack, whose every file is inside it.
struct NoPacks;

impl PackFiles for NoPacks {
    fn parts<'file>(&self, _file: &'file str) -> Option<PackFileParts<'file>> {
        None
    }

    fn vendored_file(&self, name: &str, version: &str, inside: &str) -> String {
        format!(".packs/{name}@{version}/{inside}")
    }

    fn is_inside_workspace(&self, _file: &str) -> bool {
        true
    }
}

/// The side table of an IR with one operation of `origin`, for an api with no located pointer.
fn side_table_of(origin: &Value) -> Result<SourceMap, String> {
    let api = RawApi {
        name: "tasks".to_owned(),
        layers: Vec::new(),
        merged: JsonObject::default(),
        leaf_origins: IndexMap::new(),
        locations: IndexMap::new(),
        visibility: IndexMap::new(),
    };
    let locations = IndexMap::new();
    let context = FinalizeContext::new(&api, &locations, &NoPacks);
    let ir = support::json(&json!({ "operations": [{ "origin": origin }] }))?;

    finalize_source_map(&ir, &context).map_err(|error| error.what().to_owned())
}

#[test]
fn a_core_origin_and_one_copied_from_another_api_have_no_entry() -> Result<(), String> {
    for origin in [
        json!({ "layer": "core", "pointer": "/formats/bare" }),
        json!({ "api": "notes", "layer": "api", "pointer": "/not/in/this/api" }),
    ] {
        let side_table = side_table_of(&origin)?;

        assert_eq!(side_table.locations.len(), 0, "origin {origin}");
    }

    Ok(())
}

#[test]
fn an_origin_in_no_source_table_is_an_internal_error_naming_it() {
    let origin = json!({ "layer": "api", "pointer": "/not/in/this/api" });
    let failure = side_table_of(&origin).expect_err("no table holds the origin");

    assert!(
        failure.contains("the origin 'api#/not/in/this/api' at '/operations/0/origin' of api 'tasks' is in no source table"),
        "{failure}"
    );
}

#[test]
fn an_origin_on_the_workspace_layer_is_an_internal_error() {
    let origin = json!({ "layer": "workspace", "pointer": "" });
    let failure = side_table_of(&origin).expect_err("no IR element is on the workspace layer");

    assert!(
        failure.contains(
            "the origin at '/operations/0/origin' of api 'tasks' has no valid layer or pointer"
        ),
        "{failure}"
    );
}

#[test]
fn a_side_table_its_schema_refuses_is_an_internal_error() -> Result<(), serde_json::Error> {
    let side_table: SourceMap = serde_json::from_value(json!({
        "irRevision": seampact_ir::IR_REVISION,
        "locations": {
            "core#/formats/bare": { "file": "api.yaml", "line": 1, "column": 1, "endLine": 1, "endColumn": 2 }
        }
    }))?;
    let failure =
        finalize_assert_source_map("tasks", &side_table).expect_err("a core origin has no entry");

    assert!(
        failure
            .what()
            .contains("finalize built an invalid side table for api 'tasks'"),
        "{}",
        failure.what()
    );

    Ok(())
}
