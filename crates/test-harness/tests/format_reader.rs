//! Reading the responses of a wire format back into bare terms.
#![allow(
    clippy::unwrap_used,
    reason = "a helper fails the test as the test would"
)]

mod support;

use seampact_ir::{Template, WireFormat};
use seampact_json::JsonValue;
use seampact_test_harness::{FormatReader, ReadBody, SentRequest};
use support::{PackContracts, value};

const ITEM: &str = r#"{"taskId":"t1","title":"first","state":"open"}"#;
const TASK_PATH: &str = "/v1/channels/c1/tasks/t1";
const TASKS_PATH: &str = "/v1/channels/c1/tasks";

fn read(pack: &str, status: u16, body: &JsonValue, method: &str, path: &str) -> ReadBody {
    let contracts = PackContracts::of(pack);
    let operations = contracts
        .contracts()
        .into_iter()
        .flat_map(|contract| &contract.operations);
    let reader = FormatReader::try_new(
        contracts.format(),
        contracts.paging(),
        operations,
        contracts.route_formats(),
    )
    .unwrap();

    reader.read(status, body, SentRequest { method, path })
}

fn item_of(pack: &str, status: u16, body: &str) -> ReadBody {
    read(pack, status, &value(body), "GET", TASK_PATH)
}

fn page_of(pack: &str, body: &str) -> ReadBody {
    read(
        pack,
        200,
        &value(body),
        "GET",
        &format!("{TASKS_PATH}?page=1"),
    )
}

#[test]
fn a_bare_body_is_not_an_enveloped_one() {
    let tasks = r#"[{"taskId":"t1","title":"first"}]"#;

    for pack in ["hal", "api-platform", "jsonapi"] {
        assert_ne!(item_of(pack, 200, ITEM).failures, [""; 0], "item of {pack}");
        assert_ne!(page_of(pack, tasks).failures, [""; 0], "page of {pack}");
    }
}

#[test]
fn a_hal_page_reads_back_to_its_items() {
    let page = r#"{"_embedded":{"tasks":[{"_links":{"self":{"href":"/v1/tasks/t1"}},"taskId":"t1"}]},
        "_links":{"self":{"href":"/v1/tasks"},"next":{"href":"/v1/tasks?page=1"}},
        "page":{"size":10,"totalElements":1,"totalPages":1,"number":0}}"#;

    let body = page_of("hal", page);

    assert_eq!(body.failures, [""; 0]);
    assert_eq!(body.json, value(r#"[{"taskId":"t1"}]"#));
}

#[test]
fn a_jsonapi_record_is_rebuilt_from_its_id_and_attributes() {
    let item = r#"{"data":{"type":"tasks","id":"t1","attributes":{"title":"first","state":"open"},
        "links":{"self":"/v1/channels/c1/tasks/t1"}}}"#;

    let body = item_of("jsonapi", 200, item);

    assert_eq!(body.failures, [""; 0]);
    assert_eq!(body.json, value(ITEM));
}

#[test]
fn a_route_that_keeps_the_bare_format_is_read_in_it() {
    let health = value(r#"{"status":"ok"}"#);
    let problem =
        value(r#"{"type":"api.internal","title":"Internal","status":500,"code":"api.internal"}"#);

    let success = read("jsonapi", 200, &health, "GET", "/v1/health");
    let error = read("jsonapi", 500, &problem, "GET", "/v1/health");

    assert_eq!(success.json, health);
    assert_eq!(success.failures, [""; 0]);
    assert_eq!(error.failures, [""; 0]);
    assert_eq!(
        error.json,
        value(r#"{"code":"api.internal","title":"Internal","status":500}"#)
    );
}

#[test]
fn a_broken_literal_text_or_repeated_slot_fails() {
    let jsonld_item = format!(
        r#"{{"@context":"/contexts/Task","@id":"{TASK_PATH}","@type":"Task","taskId":"t1"}}"#
    );
    let jsonld_error = r#"{"@context":"/contexts/Error","@id":"/errors/422","@type":"Error",
        "type":"/errors/422","title":"Invalid","status":422,"code":"api.schema_invalid"}"#;
    let hal_error = r#"{"type":"api.schema_invalid","title":"Invalid","status":422,
        "code":"api.schema_invalid"}"#;

    assert_eq!(item_of("api-platform", 200, &jsonld_item).failures, [""; 0]);
    assert_eq!(item_of("api-platform", 422, jsonld_error).failures, [""; 0]);
    assert_eq!(item_of("hal", 422, hal_error).failures, [""; 0]);

    let broken = [
        (
            "api-platform",
            422,
            jsonld_error.replace(r#""@type":"Error""#, r#""@type":"NotError""#),
            "/@type: expected \"Error\", got \"NotError\"",
        ),
        (
            "api-platform",
            200,
            jsonld_item.replace("/contexts/", "/wrong/"),
            "does not fit the text template '/contexts/${resource}'",
        ),
        (
            "api-platform",
            200,
            jsonld_item.replace(r#""@type":"Task""#, r#""@type":"Channel""#),
            "the slot $resource reads",
        ),
        (
            "hal",
            422,
            hal_error.replace(r#""type":"api.schema_invalid""#, r#""type":"api.other""#),
            "the slot $code reads",
        ),
    ];

    for (pack, status, body, expected) in broken {
        let failures = item_of(pack, status, &body).failures.join(", ");

        assert!(failures.contains(expected), "input {body}: {failures}");
    }
}

#[test]
fn a_response_the_reader_cannot_place_fails_by_name() {
    let item = format!(
        r#"{{"taskId":"t1","title":"first","state":"open","_links":{{"self":{{"href":"{TASK_PATH}"}}}}}}"#
    );
    let service_path = format!("/internal{TASK_PATH}");

    let service = read("hal", 200, &value(&item), "GET", &service_path);
    let head = read("hal", 200, &value(&item), "HEAD", TASK_PATH);

    assert_eq!(service.json, value(ITEM));
    assert_eq!(head.json, value(ITEM));

    let cases = [
        (
            read("hal", 200, &value(&item), "GET", "/v1/unknown"),
            "no operation of the contract answers GET /v1/unknown, so the suite cannot tell which shape of format 'hal' to read",
        ),
        (
            item_of("hal", 202, &item),
            "the operation 'getTask' declares no 202 response",
        ),
        (
            item_of("hal", 200, ITEM),
            "the body is no item of format 'hal' (/_links: member is absent)",
        ),
        (
            page_of(
                "hal",
                r#"{"_embedded":{"tasks":[],"channels":[]},"_links":{},"page":{}}"#,
            ),
            "the body is no page of format 'hal' (/_embedded: the members tasks, channels could each be the one named by $collection)",
        ),
    ];

    for (body, expected) in cases {
        assert_eq!(body.failures, [expected]);
    }
}

fn refusal_of_error_body(body: &str) -> String {
    let contracts = PackContracts::of("hal");
    let format = WireFormat {
        id: seampact_ir::FormatId::new("acme".to_owned()),
        ..contracts.format().clone()
    };
    let body: Template = serde_json::from_str(body).unwrap();
    let format = WireFormat {
        error: seampact_ir::ErrorShape {
            body,
            ..format.error.clone()
        },
        ..format
    };

    FormatReader::try_new(&format, None, [], [])
        .map(|_| ())
        .unwrap_err()
        .to_string()
}

#[test]
fn a_template_that_cannot_be_inverted_is_refused_by_name() {
    let code_in_text = r#"{"kind":"object","members":[{"name":{"kind":"text","text":"type"},
        "value":{"kind":"text","parts":[{"kind":"text","text":"https://e/"},
        {"kind":"slot","slot":"code","path":[]}]}}]}"#;
    let no_code = r#"{"kind":"object","members":[]}"#;
    let member_path = r#"{"kind":"object","members":[
        {"name":{"kind":"text","text":"code"},"value":{"kind":"slot","slot":"code","path":[]}},
        {"name":{"kind":"text","text":"kind"},"value":{"kind":"slot","slot":"params","path":["kind"]}}]}"#;
    let named_beside_merge = r#"{"kind":"object","merge":"params","members":[
        {"name":{"kind":"slot","slot":"code"},"value":{"kind":"slot","slot":"code","path":[]}}]}"#;

    let cases = [
        (
            code_in_text,
            "format 'acme', error: the member 'type' writes the code only inside a text template, which cannot be read back",
        ),
        (
            no_code,
            "format 'acme', error: the body writes no '$code' member",
        ),
        (
            member_path,
            "format 'acme', error: the slot '$params.kind' cannot be read back",
        ),
        (
            named_beside_merge,
            "format 'acme', error: a member named by a slot beside '$merge: $params' cannot be read back",
        ),
    ];

    for (body, expected) in cases {
        assert_eq!(refusal_of_error_body(body), expected);
    }
}
