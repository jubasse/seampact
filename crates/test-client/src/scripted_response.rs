use seampact_json::{JsonObject, JsonReadError, JsonValue};
use seampact_test_harness::{BareShape, array_at, object_at, status_at, string_at};

use crate::header_map::header_map_at;
use crate::member_fault::{member_fault, optional_member};

const RESPONSE_MEMBERS: [&str; 5] = ["status", "shape", "body", "raw", "headers"];
const RAW_MEMBERS: [&str; 2] = ["contentType", "text"];

/// The shapes a case writes, in the order an "unknown shape" message lists them.
const SHAPES: [BareShape; 6] = [
    BareShape::Item,
    BareShape::List,
    BareShape::Page,
    BareShape::Table,
    BareShape::Error,
    BareShape::Empty,
];

/// What the fake server answers a step's request with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptedResponse {
    /// The HTTP status.
    pub status: u16,
    /// The body.
    pub content: ResponseContent,
    /// Headers added to the response as written.
    pub headers: Vec<(String, String)>,
}

/// The body of a scripted response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResponseContent {
    /// A value in bare terms, written through the operation's format and paging style.
    Shaped {
        /// What the value is.
        shape: BareShape,
        /// The value; `null` for [`BareShape::Empty`].
        value: JsonValue,
    },
    /// Bytes sent as written.
    Raw {
        /// The `content-type`.
        content_type: String,
        /// The body.
        text: String,
    },
}

impl ScriptedResponse {
    pub(crate) fn read(value: Option<&JsonValue>, pointer: &str) -> Result<Self, JsonReadError> {
        let response = object_at(value, pointer, Some(&RESPONSE_MEMBERS))?;
        let status = status_at(response.get("status"), &format!("{pointer}/status"))?;
        let content = ResponseContent::read(response, pointer)?;

        let headers_pointer = format!("{pointer}/headers");
        let headers = match optional_member(response.get("headers"), &headers_pointer)? {
            Some(headers) => header_map_at(Some(headers), &headers_pointer)?,
            None => Vec::new(),
        };

        Ok(Self {
            status,
            content,
            headers,
        })
    }
}

impl ResponseContent {
    fn read(response: &JsonObject, pointer: &str) -> Result<Self, JsonReadError> {
        let Some(raw) = response.get("raw") else {
            return Self::read_shaped(response, pointer);
        };

        if response.contains_key("shape") || response.contains_key("body") {
            return Err(member_fault(
                &format!("{pointer}/raw"),
                "`raw` takes the place of `shape` and `body`",
            ));
        }

        let raw_pointer = format!("{pointer}/raw");
        let raw = object_at(Some(raw), &raw_pointer, Some(&RAW_MEMBERS))?;
        let content_type = string_at(
            raw.get("contentType"),
            &format!("{raw_pointer}/contentType"),
        )?;
        let text = string_at(raw.get("text"), &format!("{raw_pointer}/text"))?;

        Ok(Self::Raw {
            content_type: content_type.to_owned(),
            text: text.to_owned(),
        })
    }

    fn read_shaped(response: &JsonObject, pointer: &str) -> Result<Self, JsonReadError> {
        let shape_pointer = format!("{pointer}/shape");
        let name = string_at(response.get("shape"), &shape_pointer)?;
        let Some(shape) = SHAPES.into_iter().find(|shape| shape.as_str() == name) else {
            let known = SHAPES.map(BareShape::as_str).join(", ");

            return Err(member_fault(
                &shape_pointer,
                format!("unknown shape '{name}'; use one of {known}"),
            ));
        };

        let body_pointer = format!("{pointer}/body");
        let value = response.get("body");

        check_body(shape, value, &body_pointer)?;

        Ok(Self::Shaped {
            shape,
            value: value.cloned().unwrap_or(JsonValue::Null),
        })
    }
}

fn check_body(
    shape: BareShape,
    body: Option<&JsonValue>,
    pointer: &str,
) -> Result<(), JsonReadError> {
    match shape {
        BareShape::Empty if body.is_some() => {
            Err(member_fault(pointer, "an `empty` response has no `body`"))
        }
        BareShape::Empty => Ok(()),
        BareShape::Item | BareShape::Table => object_at(body, pointer, None).map(|_| ()),
        BareShape::List => array_at(body, pointer).map(|_| ()),
        BareShape::Page => {
            let page = object_at(body, pointer, None)?;

            array_at(page.get("items"), &format!("{pointer}/items")).map(|_| ())
        }
        BareShape::Error => {
            let error = object_at(body, pointer, None)?;

            string_at(error.get("code"), &format!("{pointer}/code")).map(|_| ())
        }
    }
}
