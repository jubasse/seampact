//! The response headers the boundary derives from the contract: the entity tag of a versioned item and the link of a
//! deprecated operation to its successor.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use serde_json::Value;

use crate::failure::Failure;
use crate::input_value::MAX_SAFE_INTEGER;
use crate::json_number;
use crate::request::RequestContract;

/// Every byte but RFC 3986 `unreserved`, so a value never breaks out of its path segment or of the link.
pub(crate) const NOT_UNRESERVED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// The version of an item as a strong entity tag, `"7"`, as the client sends it back in `If-Match`.
///
/// `field` is the member of the item that holds the version, for the message.
///
/// # Errors
///
/// The unexpected failure of a version that is neither a safe integer nor a text an entity tag can hold.
pub fn entity_tag(field: &str, version: &impl Serialize) -> Result<String, Failure> {
    let version = serde_json::to_value(version).map_err(Failure::unexpected)?;

    match tag_text(&version) {
        Some(text) => Ok(format!("\"{text}\"")),
        None => Err(Failure::unexpected(format!(
            "the handler answered an item whose version field '{field}' is no safe integer or entity tag text, so its \
             ETag cannot be written"
        ))),
    }
}

/// The value of the `Link` header of an operation to its successor: `<target>; rel="<relation>"`.
///
/// The target is `successor`, a path such as `/v1/tasks/{taskId}`, where each parameter takes the value of the same
/// name in the path of the request.
///
/// # Errors
///
/// The unexpected failure of a successor with a parameter the path of the request has not.
pub fn successor_link(
    request: &RequestContract,
    raw_path: &str,
    successor: &str,
    relation: &str,
) -> Result<String, Failure> {
    let segments: Option<Vec<String>> = successor
        .split('/')
        .map(|segment| match parameter_name(segment) {
            Some(name) => request
                .path_text(raw_path, name)
                .map(|value| utf8_percent_encode(&value, NOT_UNRESERVED).to_string()),
            None => Some(segment.to_owned()),
        })
        .collect();

    match segments {
        Some(segments) => Ok(format!("<{}>; rel=\"{relation}\"", segments.join("/"))),
        None => Err(Failure::unexpected(format!(
            "the successor path '{successor}' names a parameter the request has not. Run `seampact generate` again."
        ))),
    }
}

fn parameter_name(segment: &str) -> Option<&str> {
    segment.strip_prefix('{')?.strip_suffix('}')
}

fn tag_text(version: &Value) -> Option<String> {
    match version {
        Value::String(text) => text.bytes().all(is_tag_byte).then(|| text.clone()),
        Value::Number(number) => number
            .as_i64()
            .or_else(|| json_number::from_double(number.as_f64()?)?.as_i64())
            .filter(|integer| integer.unsigned_abs() <= MAX_SAFE_INTEGER.unsigned_abs())
            .map(|integer| integer.to_string()),
        Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => None,
    }
}

/// RFC 9110 section 8.8.3: a visible ASCII character but the quote.
fn is_tag_byte(byte: u8) -> bool {
    byte.is_ascii_graphic() && byte != b'"'
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parameter::{ParameterRule, ScalarDecoding, WireDecoding};
    use crate::path_template::{PathSegment, PathTemplate};
    use serde_json::json;

    const LEGACY_NOTE: RequestContract = RequestContract::new(PathTemplate::new(&[
        PathSegment::Literal("notes"),
        PathSegment::Parameter(ParameterRule::new(
            "noteId",
            WireDecoding::One(ScalarDecoding::Text),
        )),
        PathSegment::Literal("legacy"),
    ]));

    #[test]
    fn a_safe_integer_or_a_visible_text_is_an_entity_tag() {
        let cases = [
            (json!(7), Some("\"7\"")),
            (json!(-1), Some("\"-1\"")),
            (json!(7.0), Some("\"7\"")),
            (json!("a!~"), Some("\"a!~\"")),
            (json!(""), Some("\"\"")),
            (
                json!(9_007_199_254_740_991_i64),
                Some("\"9007199254740991\""),
            ),
            (json!(9_007_199_254_740_992_i64), None),
            (json!(1.5), None),
            (json!("a b"), None),
            (json!("a\"b"), None),
            (json!("caf\u{e9}"), None),
            (json!("a\r\nb"), None),
            (json!(null), None),
            (json!(true), None),
        ];

        for (version, expected) in cases {
            assert_eq!(
                entity_tag("revision", &version).ok().as_deref(),
                expected,
                "version {version}"
            );
        }
    }

    #[test]
    fn a_successor_takes_the_parameters_of_the_request_encoded_as_one_segment() {
        let cases = [
            ("7", "7"),
            ("007", "007"),
            ("a%2Fb%3E%3B", "a%2Fb%3E%3B"),
            ("%7e-._", "~-._"),
            ("caf%c3%a9", "caf%C3%A9"),
            ("50%", "50%25"),
            ("a+b", "a%2Bb"),
        ];

        for (sent, expected) in cases {
            let link = successor_link(
                &LEGACY_NOTE,
                &format!("/notes/{sent}/legacy"),
                "/v2/notes/{noteId}",
                "successor-version",
            );

            assert_eq!(
                link.ok(),
                Some(format!("</v2/notes/{expected}>; rel=\"successor-version\"")),
                "sent {sent}"
            );
        }
    }

    #[test]
    fn a_successor_with_a_parameter_of_its_own_is_unexpected() {
        let link = successor_link(
            &LEGACY_NOTE,
            "/notes/7/legacy",
            "/v2/{otherId}",
            "successor-version",
        );

        assert!(link.is_err());
    }
}
