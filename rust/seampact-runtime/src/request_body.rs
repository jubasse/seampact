//! What the contract accepts as a body, and the body decoded from its bytes.

use std::fmt;

use serde_json::Value;

use crate::content_coding::{ContentCoding, DecodeCodingError};
use crate::headers::Headers;
use crate::issue::{Issue, RequestPart};
use crate::request::RequestRefusal;
use crate::strict_json;

const CHARSET_PARAMETER: &str = "charset=";
const UTF8_CHARSETS: [&str; 2] = ["utf-8", "utf8"];

/// Whether the decoded request keeps the bytes of its body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RawBody {
    /// Only the value is kept.
    Dropped,
    /// Kept for a signature check, after the content coding is undone.
    Kept,
}

/// The JSON body an operation accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BodyContract {
    media: &'static str,
    limit_bytes: usize,
    raw_body: RawBody,
}

impl BodyContract {
    /// A body of a media type, in lower case, whose bytes stay within a limit, compressed or not.
    #[must_use]
    pub const fn new(media: &'static str, limit_bytes: usize, raw_body: RawBody) -> Self {
        Self {
            media,
            limit_bytes,
            raw_body,
        }
    }

    /// The coding the headers name, or the refusal they already decide.
    fn read_headers(&self, headers: &Headers) -> Result<ContentCoding, RequestRefusal> {
        let content_type = headers.text("content-type").unwrap_or_default();

        if media_essence(&content_type) != self.media {
            return Err(RequestRefusal::UnsupportedMediaType);
        }

        if is_over(headers.text("content-length").as_deref(), self.limit_bytes) {
            return Err(self.too_large());
        }

        if charset(&content_type).is_some_and(|name| !UTF8_CHARSETS.contains(&name.as_str())) {
            return Err(RequestRefusal::UnsupportedMediaType);
        }

        match headers.text("content-encoding") {
            None => Ok(ContentCoding::Identity),
            Some(value) => {
                ContentCoding::from_header(&value).ok_or(RequestRefusal::UnsupportedMediaType)
            }
        }
    }

    fn too_large(&self) -> RequestRefusal {
        RequestRefusal::PayloadTooLarge {
            limit_bytes: self.limit_bytes,
        }
    }
}

/// A body still to be read, with what its headers said.
#[derive(Clone, Debug)]
pub(crate) struct PendingBody {
    contract: BodyContract,
    /// Held back when no header announced a body, as HTTP/2 allows: it counts only if bytes come.
    coding: Result<ContentCoding, RequestRefusal>,
}

impl PendingBody {
    /// Refuses, before any byte is read, an announced body whose headers do not fit the contract.
    pub(crate) fn open(contract: BodyContract, headers: &Headers) -> Result<Self, RequestRefusal> {
        let coding = contract.read_headers(headers);

        if announces_body(headers) {
            coding.clone()?;
        }

        Ok(Self { contract, coding })
    }

    pub(crate) fn limit_bytes(&self) -> usize {
        self.contract.limit_bytes
    }

    /// The body's value, or none when it has no byte.
    pub(crate) fn decode(self, encoded: &[u8]) -> Result<Option<DecodedBody>, RequestRefusal> {
        if encoded.is_empty() {
            return Ok(None);
        }

        let raw = self
            .coding?
            .decode(encoded, self.contract.limit_bytes)
            .map_err(|error| match error {
                DecodeCodingError::TooLarge => self.contract.too_large(),
                DecodeCodingError::Corrupt => malformed_body(),
            })?;

        if raw.is_empty() {
            return Ok(None);
        }

        let value = strict_json::parse(&raw).map_err(|_| malformed_body())?;
        let raw = match self.contract.raw_body {
            RawBody::Kept => Some(raw.into_owned()),
            RawBody::Dropped => None,
        };

        Ok(Some(DecodedBody { value, raw }))
    }
}

/// A body read as JSON. `Debug` shows nothing of it.
#[derive(Clone, PartialEq)]
pub(crate) struct DecodedBody {
    pub(crate) value: Value,
    pub(crate) raw: Option<Vec<u8>>,
}

impl fmt::Debug for DecodedBody {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DecodedBody")
            .finish_non_exhaustive()
    }
}

fn malformed_body() -> RequestRefusal {
    RequestRefusal::Malformed(Issue::new(RequestPart::Body, "", "type"))
}

fn announces_body(headers: &Headers) -> bool {
    let has_length = headers
        .text("content-length")
        .is_some_and(|length| length != "0");

    has_length || headers.text("transfer-encoding").is_some()
}

/// Whether a declared length is over the limit. One that is not a number is left to the bounded read.
fn is_over(declared_length: Option<&str>, limit_bytes: usize) -> bool {
    let digits = declared_length
        .filter(|length| !length.is_empty() && length.bytes().all(|byte| byte.is_ascii_digit()));

    // Digits that do not fit are a length past any limit.
    digits.is_some_and(|digits| {
        digits
            .parse::<usize>()
            .map_or(true, |length| length > limit_bytes)
    })
}

/// The media type alone. A `+json` suffix is another media type.
fn media_essence(content_type: &str) -> String {
    let (essence, _) = content_type.split_once(';').unwrap_or((content_type, ""));

    essence.trim().to_ascii_lowercase()
}

/// The charset a content type names, in lower case and without quotes.
fn charset(content_type: &str) -> Option<String> {
    let parameters = content_type.split(';').skip(1);

    parameters
        .map(|parameter| parameter.trim().to_ascii_lowercase())
        .find_map(|parameter| {
            let name = parameter.strip_prefix(CHARSET_PARAMETER)?;

            Some(name.trim_matches('"').to_owned())
        })
}
