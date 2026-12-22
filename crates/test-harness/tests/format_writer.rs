//! Writing bare responses in a wire format, and reading them back with the format reader.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a helper fails the test as the test would"
)]

mod support;

use seampact_json::{JsonObject, JsonValue};
use seampact_test_harness::{
    BareResponse, BareShape, FormatReader, FormatWriter, HarnessError, ReadBody, SentRequest,
    WrittenResponse,
};
use support::{PackContracts, value};

const TASK_PATH: &str = "/v1/channels/c1/tasks/t1";
const TASKS_PATH: &str = "/v1/channels/c1/tasks";
const BATCH_PATH: &str = "/v1/channels/c1/tasks/batch";
const ITEM: &str = r#"{"taskId":"t1","title":"first","assignee":null,"tags":["a"]}"#;
const PAGE: &str = r#"[{"taskId":"t1","title":"first"},{"taskId":"t2","title":"second"}]"#;
const ERROR: &str = r#"{"code":"TASK_LOCKED","nature":"conflict","title":"Locked","status":409,
    "detail":"the task is locked","instance":"/v1/tasks/t1","traceId":"abc","lockedBy":"u1"}"#;

/// The facts a handler and the boundary give a page and an item of a pack that writes links.
const ITEM_FACTS: &str = r#"{"self":"/v1/tasks/t1","resource":"Task","collection":"tasks"}"#;
const PAGE_FACTS: &str = r#"{"self":"/v1/tasks?page=2","first":"/v1/tasks?page=1",
    "previous":"/v1/tasks?page=1","next":"/v1/tasks?page=3","last":"/v1/tasks?page=3",
    "path":"/v1/tasks","resource":"Task","collection":"tasks","page":2,"limit":2,"total":6,
    "totalPages":3,"from":3,"to":4,"itemSelf":["/v1/tasks/t1","/v1/tasks/t2"]}"#;

fn all_contracts() -> Vec<(&'static str, PackContracts)> {
    let mut contracts = vec![("default", PackContracts::reference())];

    for pack in ["hal", "api-platform", "laravel", "spring", "jsonapi"] {
        contracts.push((pack, PackContracts::of(pack)));
    }

    contracts
}

fn facts(text: &str) -> JsonObject {
    match value(text) {
        JsonValue::Object(members) => members,
        other => panic!("facts are an object, got {other:?}"),
    }
}

fn write(
    contracts: &PackContracts,
    shape: BareShape,
    bare: &JsonValue,
    given: &JsonObject,
) -> Result<WrittenResponse, HarnessError> {
    let writer = FormatWriter::try_new(contracts.format(), contracts.paging())?;

    writer.write(BareResponse {
        shape,
        value: bare,
        facts: given,
        id_property: Some("taskId"),
    })
}

fn read(
    contracts: &PackContracts,
    status: u16,
    body: &JsonValue,
    method: &str,
    path: &str,
) -> ReadBody {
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

/// Writes `bare`, reads the body back through the reader and returns what was written.
fn assert_round_trip(
    name: &str,
    contracts: &PackContracts,
    shape: BareShape,
    bare: &str,
    given: &str,
    (status, method, path): (u16, &str, &str),
) -> WrittenResponse {
    let bare = value(bare);
    let written = write(contracts, shape, &bare, &facts(given)).unwrap();
    let body = written.body.clone().unwrap();
    let back = read(contracts, status, &body, method, path);

    let mut expected = bare;

    if let JsonValue::Object(members) = &mut expected {
        for unread in &written.unread_members {
            members.remove(unread);
        }
    }

    assert_eq!(back.failures, [""; 0], "{shape} of {name}");
    assert_eq!(back.json, expected, "{shape} of {name}");

    written
}

#[test]
fn an_item_reads_back_in_every_format() {
    for (name, contracts) in all_contracts() {
        let written = assert_round_trip(
            name,
            &contracts,
            BareShape::Item,
            ITEM,
            ITEM_FACTS,
            (200, "GET", TASK_PATH),
        );

        assert_eq!(
            written.media.as_deref(),
            Some(contracts.format().media.as_str()),
            "item of {name}"
        );
    }
}

#[test]
fn a_page_reads_back_to_its_items_in_every_format() {
    for (name, contracts) in all_contracts() {
        assert_round_trip(
            name,
            &contracts,
            BareShape::Page,
            PAGE,
            PAGE_FACTS,
            (200, "GET", TASKS_PATH),
        );
        assert_round_trip(
            name,
            &contracts,
            BareShape::Page,
            "[]",
            r#"{"self":"/v1/tasks","resource":"Task","collection":"tasks","path":"/v1/tasks",
                "limit":2,"total":0}"#,
            (200, "GET", TASKS_PATH),
        );
    }
}

#[test]
fn a_table_reads_back_to_its_records() {
    assert_round_trip(
        "default",
        &PackContracts::reference(),
        BareShape::Table,
        r#"{"t1":{"taskId":"t1"},"t2":null}"#,
        "{}",
        (200, "POST", BATCH_PATH),
    );
}

#[test]
fn a_list_and_a_table_are_written_in_every_format() {
    for (name, contracts) in all_contracts() {
        for (shape, bare) in [
            (BareShape::List, PAGE),
            (BareShape::Table, r#"{"t1":{"taskId":"t1"},"t2":null}"#),
        ] {
            let written = write(&contracts, shape, &value(bare), &JsonObject::new());

            assert!(written.is_ok(), "{shape} of {name}: {written:?}");
        }
    }
}

#[test]
fn an_error_reads_back_without_the_members_the_format_does_not_write() {
    let unread: [(&str, &[&str]); 6] = [
        ("default", &[]),
        ("hal", &[]),
        ("api-platform", &["nature", "instance", "traceId"]),
        ("laravel", &[]),
        ("spring", &[]),
        ("jsonapi", &["nature", "status", "instance", "traceId"]),
    ];

    for ((name, contracts), (expected_name, expected)) in all_contracts().into_iter().zip(unread) {
        assert_eq!(name, expected_name);

        let written = assert_round_trip(
            name,
            &contracts,
            BareShape::Error,
            ERROR,
            "{}",
            (409, "GET", TASK_PATH),
        );

        assert_eq!(written.unread_members, expected, "error of {name}");
        assert_eq!(
            written.media.as_deref(),
            Some(contracts.format().error.media.as_str()),
            "error of {name}"
        );
    }
}

#[test]
fn an_empty_response_has_no_body() {
    for (name, contracts) in all_contracts() {
        let written = write(
            &contracts,
            BareShape::Empty,
            &JsonValue::Null,
            &JsonObject::new(),
        )
        .unwrap();

        assert_eq!(written.body, None, "empty of {name}");
        assert_eq!(written.media, None, "empty of {name}");
    }
}

#[test]
fn the_cursor_style_writes_the_next_page_as_a_link_header() {
    let contracts = PackContracts::reference();

    let written = write(
        &contracts,
        BareShape::Page,
        &value(PAGE),
        &facts(r#"{"next":"/v1/tasks?cursor=2"}"#),
    )
    .unwrap();

    assert_eq!(written.body, Some(value(PAGE)));
    assert_eq!(
        written.headers,
        [(
            "Link".to_owned(),
            "</v1/tasks?cursor=2>; rel=\"next\"".to_owned()
        )]
    );
    assert_eq!(written.unwritten_facts, [""; 0]);
}

#[test]
fn page_facts_stand_where_the_paging_style_writes_them() {
    let hal = write(
        &PackContracts::of("hal"),
        BareShape::Page,
        &value(r#"[{"taskId":"t1"}]"#),
        &facts(
            r#"{"collection":"tasks","next":"/v1/tasks?page=1","limit":1,"total":2,
                "totalPages":2,"page":0,"itemSelf":["/v1/tasks/t1"]}"#,
        ),
    )
    .unwrap();
    let laravel = write(
        &PackContracts::of("laravel"),
        BareShape::Page,
        &value("[]"),
        &facts(r#"{"total":0}"#),
    )
    .unwrap();

    assert_eq!(
        hal.body,
        Some(value(
            r#"{"_embedded":{"tasks":[{"_links":{"self":{"href":"/v1/tasks/t1"}},"taskId":"t1"}]},
                "_links":{"next":{"href":"/v1/tasks?page=1"}},
                "page":{"size":1,"totalElements":2,"totalPages":2,"number":0}}"#
        ))
    );
    assert_eq!(
        laravel.body,
        Some(value(
            r#"{"data":[],"links":{"first":null,"last":null,"prev":null,"next":null},
                "meta":{"current_page":null,"from":null,"last_page":null,"path":null,
                    "per_page":null,"to":null,"total":0}}"#
        ))
    );
}

#[test]
fn a_fact_no_template_writes_is_reported() {
    let written = write(
        &PackContracts::of("spring"),
        BareShape::Item,
        &value(ITEM),
        &facts(r#"{"self":"/v1/tasks/t1"}"#),
    )
    .unwrap();

    assert_eq!(written.unwritten_facts, ["self"]);
}

#[test]
fn a_response_the_format_cannot_carry_is_refused_by_name() {
    let cases = [
        (
            "jsonapi",
            BareShape::Item,
            r#"{"taskId":7}"#,
            ITEM_FACTS,
            "format 'jsonapi' cannot write this item: the body reads back as",
        ),
        (
            "hal",
            BareShape::Item,
            ITEM,
            "{}",
            "format 'hal' cannot write this item: the body does not read back",
        ),
        (
            "hal",
            BareShape::Page,
            ITEM,
            PAGE_FACTS,
            "the value of a page is the array of its items",
        ),
        (
            "hal",
            BareShape::Page,
            PAGE,
            r#"{"itemSelf":["/v1/tasks/t1"]}"#,
            "the fact 'itemSelf' is an array with one URL for each of the 2 items",
        ),
        (
            "laravel",
            BareShape::Error,
            r#"{"title":"Locked"}"#,
            "{}",
            "an error has a code",
        ),
        (
            "laravel",
            BareShape::Error,
            ERROR,
            r#"{"code":"OTHER"}"#,
            "the fact 'code' names a slot the value gives",
        ),
        (
            "laravel",
            BareShape::Empty,
            ITEM,
            "{}",
            "an empty response has no value",
        ),
    ];

    for (pack, shape, bare, given, reason) in cases {
        let refusal = write(&PackContracts::of(pack), shape, &value(bare), &facts(given))
            .unwrap_err()
            .to_string();

        assert!(refusal.contains(reason), "{pack}: {refusal}");
    }
}
