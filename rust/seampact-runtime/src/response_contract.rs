//! What the contract says of an operation's successes, and the reply of each.

use serde::Serialize;
use serde_json::{Map, Value};

use crate::failure::Failure;
use crate::headers::Headers;
use crate::reply::Reply;
use crate::template::{AbsentMember, Template};

/// A success without a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EmptyResponse {
    status: u16,
}

impl EmptyResponse {
    /// A success of that status.
    #[must_use]
    pub const fn new(status: u16) -> Self {
        Self { status }
    }

    /// The reply with the headers the handler answered.
    ///
    /// # Errors
    ///
    /// The unexpected failure of a header value that HTTP cannot carry.
    pub fn reply(&self, headers: Headers) -> Result<Reply, Failure> {
        check_sendable(&headers)?;

        Ok(Reply::new(self.status, headers, Vec::new()))
    }
}

/// A success with a JSON body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JsonResponse {
    status: u16,
    media: &'static str,
    envelope: Option<(Template, AbsentMember)>,
}

impl JsonResponse {
    /// A success of that status and media type, whose body is the handler's.
    #[must_use]
    pub const fn new(status: u16, media: &'static str) -> Self {
        Self {
            status,
            media,
            envelope: None,
        }
    }

    /// The same with the format's envelope, a template that reads `payload`, `status` and `path`.
    #[must_use]
    pub const fn enveloped(mut self, body: Template, absent: AbsentMember) -> Self {
        self.envelope = Some((body, absent));

        self
    }

    /// The reply of the handler's payload, with the headers it answered. The path is the raw one.
    ///
    /// # Errors
    ///
    /// The unexpected failure of a payload that is not JSON, or of a header value that HTTP cannot carry.
    pub fn reply(
        &self,
        headers: Headers,
        raw_path: &str,
        payload: &impl Serialize,
    ) -> Result<Reply, Failure> {
        check_sendable(&headers)?;

        let body = match self.envelope {
            Some((template, absent)) => {
                let slots = Map::from_iter([
                    (
                        "payload".to_owned(),
                        serde_json::to_value(payload).map_err(Failure::unexpected)?,
                    ),
                    ("status".to_owned(), Value::from(self.status)),
                    ("path".to_owned(), Value::from(raw_path)),
                ]);

                serde_json::to_vec(&template.render(&slots, absent))
            }
            None => serde_json::to_vec(payload),
        }
        .map_err(Failure::unexpected)?;

        let mut fields = Headers::from_iter([("content-type", self.media)]);
        fields.extend(headers);

        Ok(Reply::new(self.status, fields, body))
    }
}

/// A line break in a value would let a caller write headers of its own.
pub(crate) fn check_sendable(headers: &Headers) -> Result<(), Failure> {
    match headers.unsendable() {
        Some(name) => Err(Failure::unexpected(format!(
            "the handler answered a '{name}' header with a control character; remove it from the value"
        ))),
        None => Ok(()),
    }
}
