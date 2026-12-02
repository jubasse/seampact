//! The route table values of what the plan holds typed: templates, the paging entry, the success
//! envelope and the response headers.

#[allow(dead_code, reason = "each test file uses part of the shared helpers")]
mod support;

use seampact_family_node_server::{
    ModuleImports, RouteTableOptions, ValidatorLink, response_header_value, route_entry, source_of,
    success_envelope_members, template_value,
};
use seampact_ir::Template;
use seampact_plan::bodies::{AbsentRendering, EnvelopeTemplate, SuccessEnvelope};
use seampact_plan::headers::ResponseHeaderEntry;
use seampact_plan::target_options::{CompressionOption, FrameworkEtagMode};
use seampact_target::{FrameworkRouteCheck, HookBootCheck, ImportSpecifierStyle, IrLocation};
use seampact_target_testing::{TestResult, reference_ir_with};
use serde_json::json;
use support::{FROM_FILE, operation, validators_descriptor, validators_link};

fn template(raw: serde_json::Value) -> TestResult<Template> {
    Ok(serde_json::from_value(raw)?)
}

#[test]
fn a_template_is_written_as_the_runtime_reads_it() -> TestResult {
    let mut refusals = Vec::new();
    let node = template(json!({
        "kind": "object",
        "members": [
            { "name": { "kind": "text", "text": "data" }, "value": { "kind": "slot", "slot": "payload", "path": [] } },
            { "name": { "kind": "text", "text": "tags" }, "value": {
                "kind": "each", "of": "tags",
                "as": { "kind": "slot", "slot": "item", "path": ["name"] } } },
            { "name": { "kind": "text", "text": "kind" }, "value": { "kind": "literal", "value": { "b": 1, "2": null } } },
        ],
    }))?;

    assert_eq!(
        source_of(&template_value(&node, &IrLocation::root(), &mut refusals)),
        r#"{ "kind": "object", "members": [{ "name": "data", "value": { "kind": "slot", "slot": "payload", "path": [] } }, { "name": "tags", "value": { "kind": "each", "of": "tags", "as": { "kind": "slot", "slot": "item", "path": ["name"] } } }, { "name": "kind", "value": { "kind": "literal", "value": {"2":null,"b":1} } }] }"#
    );
    assert_eq!(refusals, []);

    Ok(())
}

#[test]
fn a_template_the_runtime_cannot_render_is_refused_and_written_as_an_empty_text() -> TestResult {
    let mut refusals = Vec::new();
    let node = template(json!({ "kind": "text", "parts": [] }))?;

    assert_eq!(
        source_of(&template_value(&node, &IrLocation::root(), &mut refusals)),
        r#"{ "kind": "text", "text": "" }"#
    );
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "format.template.unsupported");

    Ok(())
}

#[test]
fn a_success_envelope_gives_its_body_absent_rendering_and_payload_path() -> TestResult {
    let mut refusals = Vec::new();
    let body = template_value(
        &template(json!({
            "kind": "object",
            "members": [{ "name": { "kind": "text", "text": "data" }, "value": { "kind": "slot", "slot": "payload", "path": [] } }],
        }))?,
        &IrLocation::root(),
        &mut refusals,
    );
    let bare = SuccessEnvelope {
        envelope: None,
        payload_path: Vec::new(),
    };
    let [bare_envelope, bare_path] = success_envelope_members(&bare);

    assert_eq!(bare_envelope.0, "envelope");
    assert_eq!(source_of(&bare_envelope.1), "undefined");
    assert_eq!(source_of(&bare_path.1), "[]");
    assert!(source_of(&body).starts_with(r#"{ "kind": "object""#));

    let wrapped = SuccessEnvelope {
        envelope: Some(EnvelopeTemplate {
            body: seampact_plan::bodies::runtime_template_of(
                &template(json!({ "kind": "slot", "slot": "payload", "path": [] }))?,
                &IrLocation::root(),
                &mut refusals,
            ),
            absent: AbsentRendering::Null,
        }),
        payload_path: vec!["data".to_owned()],
    };
    let [envelope, path] = success_envelope_members(&wrapped);

    assert_eq!(
        source_of(&envelope.1),
        r#"{ "body": { "kind": "slot", "slot": "payload", "path": [] }, "absent": "null" }"#
    );
    assert_eq!(source_of(&path.1), r#"["data"]"#);

    Ok(())
}

#[test]
fn the_response_headers_are_written_by_their_kind() {
    let text = ResponseHeaderEntry::Text {
        name: "Sunset".to_owned(),
        value: "Wed, 30 Jun 2027 00:00:00 GMT".to_owned(),
    };
    let link = ResponseHeaderEntry::SuccessorLink {
        name: "Link".to_owned(),
        path: "/v2/notes/{noteId}".to_owned(),
        rel: "successor-version".to_owned(),
    };
    let tag = ResponseHeaderEntry::EntityTag {
        name: "ETag".to_owned(),
        field: "revision".to_owned(),
    };

    assert_eq!(
        source_of(&response_header_value(&text)),
        r#"{ "kind": "text", "name": "Sunset", "value": "Wed, 30 Jun 2027 00:00:00 GMT" }"#
    );
    assert_eq!(
        source_of(&response_header_value(&link)),
        r#"{ "kind": "successorLink", "name": "Link", "path": "/v2/notes/{noteId}", "rel": "successor-version" }"#
    );
    assert_eq!(
        source_of(&response_header_value(&tag)),
        r#"{ "kind": "entityTag", "name": "ETag", "field": "revision" }"#
    );
}

fn route_entry_of(api: &str, id: &str) -> TestResult<String> {
    let ir = reference_ir_with(api, |_| Ok(()))?;
    let link = validators_link(&ir, "standard-schema")?;
    let descriptor = validators_descriptor(&ir, "standard-schema")?;
    let mut validators = ValidatorLink {
        validators: &descriptor,
        imports: ModuleImports::new(&link, FROM_FILE, ImportSpecifierStyle::Js),
    };
    let (index, operation) = operation(&ir, id)?;
    let options = RouteTableOptions {
        generator_version: "2.0.0".to_owned(),
        with_item_validators: false,
        framework_routes: FrameworkRouteCheck::Off,
        hook_check: HookBootCheck::Error,
        mount: String::new(),
        compression: CompressionOption::Off,
        framework_etag: FrameworkEtagMode::Strip,
        catch_all: true,
        import_specifiers: ImportSpecifierStyle::Js,
    };
    let mut refusals = Vec::new();
    let entry = route_entry(
        &ir,
        operation,
        &IrLocation::operation_location(index, operation.id.clone()),
        &mut validators,
        &options,
        &mut refusals,
    )?;

    assert_eq!(refusals, []);

    Ok(source_of(&entry))
}

#[test]
fn a_paged_route_carries_the_paging_entry_and_the_page_payload_path() -> TestResult {
    let entry = route_entry_of("tasksPaging", "listCapped")?;

    assert!(
        entry.contains(r#""paging": { "position": "page", "positionParam": "page", "base": 1, "limitParam": "limit", "defaultLimit": 10, "clampedLimit": 10, "handlerResult": ["more"], "absent": "omit", "body": { "kind": "object", "members": [{ "name": "data", "value": { "kind": "slot", "slot": "items", "path": [] } }"#),
        "{entry}"
    );
    assert!(entry.contains(r#""links": []"#), "{entry}");

    Ok(())
}

#[test]
fn a_deprecated_route_carries_its_etag_deprecation_sunset_and_successor_headers() -> TestResult {
    let entry = route_entry_of("tasksResponses", "legacyNote")?;

    assert!(
        entry.contains(r#""headers": [{ "kind": "entityTag", "name": "ETag", "field": "revision" }, { "kind": "text", "name": "Deprecation", "value": "@1798675200" }, { "kind": "text", "name": "Sunset", "value": "Wed, 30 Jun 2027 00:00:00 GMT" }, { "kind": "successorLink", "name": "Link", "path": "/responses/v1/notes/{noteId}", "rel": "successor-version" }]"#),
        "{entry}"
    );

    Ok(())
}

#[test]
fn a_literal_template_keeps_a_json_null() -> TestResult {
    let node = template(json!({ "kind": "literal", "value": null }))?;

    assert_eq!(
        source_of(&template_value(&node, &IrLocation::root(), &mut Vec::new())),
        r#"{ "kind": "literal", "value": null }"#
    );

    Ok(())
}
