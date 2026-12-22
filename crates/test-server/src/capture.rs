//! A value a step takes from its response, for `{{name}}` in this step and the later ones.

use regress::Regex;
use seampact_json::{JsonReadError, JsonValue, json_at_pointer};
use seampact_test_harness::{matching_at, object_at, string_at};

use crate::member_checks::{LOWERCASE_HEADER, refusal};
use crate::received_response::ReceivedResponse;

/// The variable names the runner fills from its credentials; a capture cannot take one.
pub const CREDENTIAL_VARIABLES: [&str; 8] = [
    "userToken",
    "throttledUserToken",
    "serviceJwt",
    "stripeSecret",
    "throttleRetryAfterMs",
    "throttleRetryAfterSeconds",
    "foreignServiceJwt",
    "deviceToken",
];

const BODY_CAPTURE_MEMBERS: [&str; 1] = ["body"];
const BODY_TEXT_CAPTURE_MEMBERS: [&str; 1] = ["bodyText"];
const HEADER_CAPTURE_MEMBERS: [&str; 2] = ["header", "pattern"];

/// A named value of the response.
#[derive(Debug, Clone)]
pub struct Capture {
    /// The name later placeholders use.
    pub name: String,
    /// Where the value comes from.
    pub source: CaptureSource,
}

/// Where a captured value comes from.
#[derive(Debug, Clone)]
pub enum CaptureSource {
    /// The JSON body at a JSON pointer; `""` is the whole body.
    Body(String),
    /// The exact text of the body.
    BodyText,
    /// The first group of a regular expression over a response header.
    Header {
        /// The header name, lowercase.
        header: String,
        /// The expression as the case writes it.
        written: String,
        /// The expression, which holds a capturing group.
        pattern: Regex,
    },
}

impl CaptureSource {
    /// The value the source names in `response`, `None` when the response holds none.
    pub(crate) fn value_in(&self, response: &ReceivedResponse) -> Option<JsonValue> {
        match self {
            Self::BodyText => Some(JsonValue::text(&response.text)),
            Self::Body(pointer) => json_at_pointer(response.json.as_ref()?, pointer).cloned(),
            Self::Header {
                header, pattern, ..
            } => {
                let value = response.headers.get(header).unwrap_or_default();
                let group = pattern.find(value)?.captures.first()?.clone()?;

                value.get(group).map(JsonValue::text)
            }
        }
    }

    /// The source as the case writes it.
    pub(crate) fn written(&self) -> JsonValue {
        let members = match self {
            Self::Body(pointer) => vec![("body", JsonValue::text(pointer))],
            Self::BodyText => vec![("bodyText", JsonValue::Bool(true))],
            Self::Header {
                header, written, ..
            } => vec![
                ("header", JsonValue::text(header)),
                ("pattern", JsonValue::text(written)),
            ],
        };

        JsonValue::Object(
            members
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
        )
    }
}

/// The captures of a step, in the order the case writes them.
pub(crate) fn read_captures(
    value: &JsonValue,
    pointer: &str,
) -> Result<Vec<Capture>, JsonReadError> {
    object_at(Some(value), pointer, None)?
        .iter()
        .map(|(name, source)| {
            let capture_pointer = format!("{pointer}/{name}");

            if CREDENTIAL_VARIABLES.contains(&name.as_str()) {
                return Err(refusal(
                    &capture_pointer,
                    "a capture cannot take the name of a credential",
                ));
            }

            Ok(Capture {
                name: name.clone(),
                source: read_source(source, &capture_pointer)?,
            })
        })
        .collect()
}

fn read_source(value: &JsonValue, pointer: &str) -> Result<CaptureSource, JsonReadError> {
    let holds =
        |member: &str| matches!(value, JsonValue::Object(source) if source.contains_key(member));

    if holds("bodyText") {
        return read_body_text_source(value, pointer);
    }

    if holds("body") {
        let source = object_at(Some(value), pointer, Some(&BODY_CAPTURE_MEMBERS))?;
        let body_pointer = string_at(source.get("body"), &format!("{pointer}/body"))?;

        return Ok(CaptureSource::Body(body_pointer.to_owned()));
    }

    let source = object_at(Some(value), pointer, Some(&HEADER_CAPTURE_MEMBERS))?;
    let pattern_pointer = format!("{pointer}/pattern");
    let written = string_at(source.get("pattern"), &pattern_pointer)?;
    let pattern = read_header_pattern(written, &pattern_pointer)?;
    let header = matching_at(
        source.get("header"),
        &format!("{pointer}/header"),
        LOWERCASE_HEADER,
    )?;

    Ok(CaptureSource::Header {
        header: header.to_owned(),
        written: written.to_owned(),
        pattern,
    })
}

fn read_body_text_source(value: &JsonValue, pointer: &str) -> Result<CaptureSource, JsonReadError> {
    let source = object_at(Some(value), pointer, Some(&BODY_TEXT_CAPTURE_MEMBERS))?;

    if source.get("bodyText") != Some(&JsonValue::Bool(true)) {
        return Err(refusal(
            &format!("{pointer}/bodyText"),
            "`bodyText` is `true`, the body's exact text",
        ));
    }

    Ok(CaptureSource::BodyText)
}

fn read_header_pattern(written: &str, pointer: &str) -> Result<Regex, JsonReadError> {
    let compile = |source: &str| {
        Regex::new(source)
            .map_err(|error| refusal(pointer, format!("not a regular expression: {error}")))
    };
    // An empty alternative makes any pattern match the empty text, so the match lists every group.
    let groups = compile(&format!("{written}|"))?
        .find("")
        .map_or(0, |found| found.captures.len());

    if groups == 0 {
        return Err(refusal(
            pointer,
            "the pattern holds a capturing group, whose text is captured",
        ));
    }

    compile(written)
}
