//! A JSON array of texts, as a generator writes a list of names into the code it prints.

use seampact_json::JsonValue;

/// A JSON array of the texts in `items`.
#[must_use]
pub fn texts(items: &[String]) -> JsonValue {
    JsonValue::Array(items.iter().map(|item| JsonValue::text(item)).collect())
}
