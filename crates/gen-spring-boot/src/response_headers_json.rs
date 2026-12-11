//! The response headers the boundary writes, as the JSON object of the contract table
//! (`ResponseHeaderEntries.toJson`).

use seampact_json::{JsonObject, JsonValue};
use seampact_plan::server_forms::{KeptForms, ResponseHeaderValue, StatusHeaders};

/// The headers of each kept operation's responses: operation id, then status, then the entries.
#[must_use]
pub fn response_headers_json(kept: &KeptForms) -> JsonValue {
    let mut by_operation = JsonObject::new();

    for (operation_id, statuses) in &kept.response_headers {
        by_operation.insert(
            operation_id.as_str().to_owned(),
            JsonValue::Object(statuses_json(statuses)),
        );
    }

    JsonValue::Object(by_operation)
}

fn statuses_json(statuses: &[StatusHeaders]) -> JsonObject {
    let mut by_status = JsonObject::new();

    for status_headers in statuses {
        let entries = status_headers
            .entries
            .iter()
            .map(|entry| {
                let name = JsonValue::text(&entry.name);

                match &entry.value {
                    ResponseHeaderValue::Text(value) => JsonValue::object([
                        ("kind", JsonValue::text("text")),
                        ("name", name),
                        ("value", JsonValue::text(value)),
                    ]),
                    ResponseHeaderValue::SuccessorLink { path, rel } => JsonValue::object([
                        ("kind", JsonValue::text("successorLink")),
                        ("name", name),
                        ("path", JsonValue::text(path)),
                        ("rel", JsonValue::text(rel)),
                    ]),
                    ResponseHeaderValue::EntityTag { field } => JsonValue::object([
                        ("kind", JsonValue::text("entityTag")),
                        ("name", name),
                        ("field", JsonValue::text(field)),
                    ]),
                }
            })
            .collect();

        by_status.insert(status_headers.status.to_string(), JsonValue::Array(entries));
    }

    by_status
}
