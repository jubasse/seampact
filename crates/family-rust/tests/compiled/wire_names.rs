//! Compiled by `schemas_module.rs` beside the generated module: what its types read and write.

use generated_schemas::schemas::{Folder, Notice, Presence, TaskState, Vault};
use seampact_runtime::Field;
use serde_json::{Value, json};

#[test]
fn a_struct_keeps_the_names_and_the_presence_of_its_members() {
    let written = json!({
        "type": "person",
        "lastName": null,
        "nick\"name": null,
        "aliases": ["a", null],
        "payload": null,
        "lastPayload": null,
    });
    let read: Presence = serde_json::from_value(written.clone()).unwrap();

    assert_eq!(read.type_, "person");
    assert_eq!(read.first_name, None);
    assert_eq!(read.nick_name, Field::Null);
    assert_eq!(read.payload, Value::Null);
    assert_eq!(read.last_payload, Field::Null);
    assert_eq!(serde_json::to_value(&read).unwrap(), written);

    let absent = Presence {
        nick_name: Field::Absent,
        last_payload: Field::Value(json!([1])),
        ..read
    };
    let written = serde_json::to_value(&absent).unwrap();

    assert_eq!(written.get("nick\"name"), None);
    assert_eq!(written["lastPayload"], json!([1]));
    assert_eq!(serde_json::from_value::<Presence>(written).unwrap(), absent);
}

#[test]
fn a_union_and_a_recursive_type_keep_their_json() {
    let written = json!({
        "children": [],
        "parent": { "parent": null, "children": [] },
        "lastNotice": {
            "kind": "folder.moved",
            "folder": { "children": [], "lastNotice": { "kind": "empty" } },
        },
    });
    let read: Folder = serde_json::from_value(written.clone()).unwrap();

    assert!(matches!(
        read.last_notice.as_deref(),
        Some(Notice::FolderMoved(_))
    ));
    assert_eq!(serde_json::to_value(&read).unwrap(), written);
}

#[test]
fn an_enum_keeps_its_values() {
    assert_eq!(
        serde_json::to_value(TaskState::Open).unwrap(),
        json!("open")
    );
    assert!(serde_json::from_value::<TaskState>(json!("Open")).is_err());
}

#[test]
fn a_debug_text_hides_what_is_sensitive() {
    let vault = Vault {
        owner: "ada".to_owned(),
        stream_key: Some("a-secret".to_owned()),
        a_sensitive_member_whose_name_is_long_enough_to_break_a_call: None,
    };
    let shown = format!("{vault:?}");

    assert!(shown.contains("stream_key: [redacted]"), "{shown}");
    assert!(
        shown.contains("ada") && !shown.contains("a-secret"),
        "{shown}"
    );
}
