//! The contract's paths, matched on the path as received.

use std::fmt;

use percent_encoding::percent_decode_str;
use serde_json::{Map, Value};

use crate::issue::{self, Issue, RequestPart};
use crate::parameter::ParameterRule;

const ESCAPE_DIGITS: usize = 2;

/// One segment of a contract path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PathSegment {
    /// A text to find as is, still percent-encoded.
    Literal(&'static str),
    /// A parameter that fills the whole segment.
    Parameter(ParameterRule),
}

/// A contract path, base path included, as `/v1/channels/{channelId}/tasks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PathTemplate {
    segments: &'static [PathSegment],
}

impl PathTemplate {
    /// The path of these segments; none is the root path.
    #[must_use]
    pub const fn new(segments: &'static [PathSegment]) -> Self {
        Self { segments }
    }

    /// The parameters of a path, still encoded; none when it is another path.
    ///
    /// Frameworks match a decoded path or an empty parameter, so the route they chose is not proof.
    pub(crate) fn match_path<'path>(&self, raw_path: &'path str) -> Option<RawPathValues<'path>> {
        let mut raw_segments = raw_path.strip_prefix('/')?.split('/');
        let mut values = Vec::new();

        if self.segments.is_empty() {
            return (raw_path == "/").then_some(RawPathValues { values });
        }

        for segment in self.segments {
            let raw_segment = raw_segments.next()?;

            match segment {
                PathSegment::Literal(text) if raw_segment == *text => {}
                PathSegment::Parameter(rule) if !raw_segment.is_empty() => {
                    values.push((*rule, raw_segment));
                }
                PathSegment::Literal(_) | PathSegment::Parameter(_) => return None,
            }
        }

        raw_segments
            .next()
            .is_none()
            .then_some(RawPathValues { values })
    }
}

/// Whether a path as received is one of the base paths or lies below one, so the api answers its 404.
///
/// An empty base path claims nothing: the other paths are the app's.
#[must_use]
pub(crate) fn is_under_base_path(raw_path: &str, base_paths: &[&str]) -> bool {
    base_paths
        .iter()
        .filter(|base_path| !base_path.is_empty())
        .filter_map(|base_path| raw_path.strip_prefix(base_path))
        .any(|below| below.is_empty() || below.starts_with('/'))
}

/// The encoded parameters of a matched path. `Debug` shows their names only.
pub(crate) struct RawPathValues<'path> {
    values: Vec<(ParameterRule, &'path str)>,
}

impl RawPathValues<'_> {
    /// The decoded parameters by name, or the issue of the first that is not UTF-8.
    pub(crate) fn decode(&self) -> Result<Map<String, Value>, Issue> {
        self.values
            .iter()
            .map(|(rule, raw_value)| {
                let text = decode_component(raw_value).ok_or_else(|| not_utf8_issue(rule.name))?;

                Ok((rule.name.to_owned(), rule.decode(&text, str::to_owned)))
            })
            .collect()
    }

    /// The decoded text of the parameter `name`, whatever its type.
    pub(crate) fn text(&self, name: &str) -> Option<String> {
        let (_, raw_value) = self.values.iter().find(|(rule, _)| rule.name == name)?;

        decode_component(raw_value)
    }
}

impl fmt::Debug for RawPathValues<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_set()
            .entries(self.values.iter().map(|(rule, _)| rule.name))
            .finish()
    }
}

/// The decoded text; none when its bytes are not UTF-8.
///
/// A malformed escape keeps the whole text as received, as `decodeURIComponent` leaves it on Node.
fn decode_component(raw_value: &str) -> Option<String> {
    if has_malformed_escape(raw_value) {
        return Some(raw_value.to_owned());
    }

    let decoded = percent_decode_str(raw_value).decode_utf8().ok()?;

    Some(decoded.into_owned())
}

fn has_malformed_escape(raw_value: &str) -> bool {
    raw_value.split('%').skip(1).any(|after_percent| {
        let digits = after_percent
            .bytes()
            .take(ESCAPE_DIGITS)
            .filter(u8::is_ascii_hexdigit);

        digits.count() < ESCAPE_DIGITS
    })
}

fn not_utf8_issue(name: &str) -> Issue {
    let pointer = format!("/{}", issue::pointer_token(name));

    Issue::new(RequestPart::Path, pointer, "type")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parameter::{ScalarDecoding, WireDecoding};
    use serde_json::json;

    const CHANNEL_TASK: PathTemplate = PathTemplate::new(&[
        PathSegment::Literal("v1"),
        PathSegment::Literal("channels"),
        PathSegment::Parameter(ParameterRule::new(
            "channelId",
            WireDecoding::One(ScalarDecoding::Text),
        )),
        PathSegment::Literal("tasks"),
        PathSegment::Parameter(ParameterRule::new(
            "number",
            WireDecoding::One(ScalarDecoding::Number),
        )),
    ]);

    fn decoded(raw_path: &str) -> Option<Result<Value, Issue>> {
        let values = CHANNEL_TASK.match_path(raw_path)?;

        Some(values.decode().map(Value::Object))
    }

    #[test]
    fn parameters_decode_from_the_raw_path() {
        let cases = [
            ("a/tasks/7", json!({"channelId": "a", "number": 7})),
            ("a%2Fb/tasks/x", json!({"channelId": "a/b", "number": "x"})),
            ("a+b/tasks/%37", json!({"channelId": "a+b", "number": 7})),
            (
                "%C3%A9/tasks/0",
                json!({"channelId": "\u{e9}", "number": 0}),
            ),
            (
                "%41%zz/tasks/0",
                json!({"channelId": "%41%zz", "number": 0}),
            ),
            ("a%4/tasks/0", json!({"channelId": "a%4", "number": 0})),
            ("%/tasks/0", json!({"channelId": "%", "number": 0})),
            (
                "%\u{e9}/tasks/0",
                json!({"channelId": "%\u{e9}", "number": 0}),
            ),
        ];

        for (tail, expected) in cases {
            let raw_path = format!("/v1/channels/{tail}");

            assert_eq!(decoded(&raw_path), Some(Ok(expected)), "path {raw_path}");
        }
    }

    #[test]
    fn another_path_does_not_match() {
        let paths = [
            "",
            "/",
            "v1/channels/a/tasks/7",
            "/v1/channels/a/tasks",
            "/v1/channels/a/tasks/",
            "/v1/channels/a/tasks/7/",
            "/v1/channels/a/tasks/7/more",
            "/v1/channels//tasks/7",
            "//v1/channels/a/tasks/7",
            "/v1/%63hannels/a/tasks/7",
            "/V1/channels/a/tasks/7",
        ];

        for raw_path in paths {
            assert_eq!(decoded(raw_path), None, "path {raw_path:?}");
        }
    }

    #[test]
    fn a_parameter_that_is_not_utf8_is_an_issue() {
        let expected = Issue::new(RequestPart::Path, "/channelId", "type");

        for channel in ["%FF", "%C3", "%ED%A0%80", "%C0%AF"] {
            let raw_path = format!("/v1/channels/{channel}/tasks/7");

            assert_eq!(
                decoded(&raw_path),
                Some(Err(expected.clone())),
                "path {raw_path}"
            );
        }
    }

    #[test]
    fn no_segment_is_the_root_path() {
        let root = PathTemplate::new(&[]);

        assert!(root.match_path("/").is_some());
        assert!(root.match_path("").is_none());
        assert!(root.match_path("//").is_none());
    }

    #[test]
    fn a_base_path_claims_itself_and_what_is_below_it() {
        let base_paths = ["/v1", "/admin/v2", ""];
        let cases = [
            ("/v1", true),
            ("/v1/", true),
            ("/v1/none", true),
            ("/v10", false),
            ("/admin/v2/x", true),
            ("/admin", false),
            ("/", false),
            ("", false),
        ];

        for (raw_path, expected) in cases {
            assert_eq!(
                is_under_base_path(raw_path, &base_paths),
                expected,
                "path {raw_path:?}"
            );
        }
    }

    #[test]
    fn debug_shows_no_value() {
        let values = CHANNEL_TASK.match_path("/v1/channels/secret/tasks/7");

        assert_eq!(format!("{values:?}"), r#"Some({"channelId", "number"})"#);
    }
}
