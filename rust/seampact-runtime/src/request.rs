//! Step 1 of the check order: the raw request read as the contract writes it.

use std::error::Error;
use std::fmt;

use serde_json::{Map, Value};

use crate::headers::Headers;
use crate::input_value::MAX_SAFE_INTEGER;
use crate::issue::Issue;
use crate::parameter::{ParameterRule, ScalarDecoding, WireDecoding};
use crate::path_template::PathTemplate;
use crate::query;
use crate::request_body::{BodyContract, DecodedBody, PendingBody};

/// What the contract says of an operation's request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestContract {
    path: PathTemplate,
    query: &'static [ParameterRule],
    headers: &'static [ParameterRule],
    body: Option<BodyContract>,
}

impl RequestContract {
    /// A request with that path and nothing else: a body sent all the same is never read.
    #[must_use]
    pub const fn new(path: PathTemplate) -> Self {
        Self {
            path,
            query: &[],
            headers: &[],
            body: None,
        }
    }

    /// The same with the query parameters the operation declares.
    #[must_use]
    pub const fn with_query(mut self, query: &'static [ParameterRule]) -> Self {
        self.query = query;

        self
    }

    /// The same with the headers the operation declares, named in lower case.
    #[must_use]
    pub const fn with_headers(mut self, headers: &'static [ParameterRule]) -> Self {
        self.headers = headers;

        self
    }

    /// The same with the body the operation accepts.
    #[must_use]
    pub const fn with_body(mut self, body: BodyContract) -> Self {
        self.body = Some(body);

        self
    }

    /// The decoded text of the parameter `name` in the path of a request; none when the path has not that parameter.
    pub(crate) fn path_text(&self, raw_path: &str, name: &str) -> Option<String> {
        self.path.match_path(raw_path)?.text(name)
    }

    /// Decodes all that comes before the body.
    ///
    /// The path and the query are those of the request line, still percent-encoded and without the
    /// `?`; never a path the framework decoded or normalised.
    ///
    /// # Errors
    ///
    /// The refusal of a request that is another path's, has a path parameter that is not UTF-8, or
    /// announces a body the contract does not accept. No byte of the body needs reading then.
    pub fn open(
        &self,
        raw_path: &str,
        raw_query: &str,
        headers: &Headers,
    ) -> Result<RequestHead, RequestRefusal> {
        let path = self
            .path
            .match_path(raw_path)
            .ok_or(RequestRefusal::UnknownRoute)?
            .decode()
            .map_err(RequestRefusal::Malformed)?;
        let body = self
            .body
            .map(|contract| PendingBody::open(contract, headers))
            .transpose()?;

        Ok(RequestHead {
            path,
            query: query::decode(self.query, raw_query),
            headers: decode_headers(self.headers, headers),
            header_rules: self.headers,
            body,
        })
    }
}

/// A header the contract does not declare is ignored: clients and proxies add their own.
fn decode_headers(rules: &[ParameterRule], headers: &Headers) -> Map<String, Value> {
    rules
        .iter()
        .filter_map(|rule| {
            let text = headers.text(rule.name)?;

            Some((rule.name.to_owned(), rule.decode(&text, str::to_owned)))
        })
        .collect()
}

/// A request decoded up to its body. `Debug` shows no value.
#[derive(Clone)]
pub struct RequestHead {
    path: Map<String, Value>,
    query: Map<String, Value>,
    headers: Map<String, Value>,
    header_rules: &'static [ParameterRule],
    body: Option<PendingBody>,
}

impl RequestHead {
    /// The most bytes to read from the body; none when it is not to be read at all.
    ///
    /// A longer body is [`RequestRefusal::PayloadTooLarge`] with this limit.
    #[must_use]
    pub fn body_limit_bytes(&self) -> Option<usize> {
        self.body.as_ref().map(PendingBody::limit_bytes)
    }

    /// Completes the request with the bytes of its body as received, empty when there is none.
    ///
    /// # Errors
    ///
    /// The refusal of a body that is over the limit once decompressed, is not of the contract's
    /// media type, or is not one JSON document: corrupt, with a member twice, or nested too deep.
    pub fn decode_body(self, encoded_body: &[u8]) -> Result<DecodedRequest, RequestRefusal> {
        let body = match self.body {
            Some(pending) => pending.decode(encoded_body)?,
            None => None,
        };

        Ok(DecodedRequest {
            path: self.path,
            query: self.query,
            headers: self.headers,
            header_rules: self.header_rules,
            body,
        })
    }
}

impl fmt::Debug for RequestHead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RequestHead")
            .field("body", &self.body)
            .finish_non_exhaustive()
    }
}

/// A request as the contract's types write it, not validated yet. `Debug` shows no value.
#[derive(Clone, PartialEq)]
pub struct DecodedRequest {
    path: Map<String, Value>,
    query: Map<String, Value>,
    headers: Map<String, Value>,
    header_rules: &'static [ParameterRule],
    body: Option<DecodedBody>,
}

impl DecodedRequest {
    /// The path parameters by name.
    #[must_use]
    pub fn path(&self) -> &Map<String, Value> {
        &self.path
    }

    /// The query parameters by name, undeclared ones included.
    #[must_use]
    pub fn query(&self) -> &Map<String, Value> {
        &self.query
    }

    /// The declared headers by lower-case name.
    #[must_use]
    pub fn headers(&self) -> &Map<String, Value> {
        &self.headers
    }

    /// Writes in the decoded query the limit the handler of a list is served: the default when none
    /// was sent, the clamped limit for a larger one. Any other sent value is kept.
    ///
    /// Call it before the validation: only a sent integer above the clamp, up to 2^53 - 1, is replaced,
    /// so a wrong value is still refused.
    pub fn serve_limit(
        &mut self,
        limit_param: &str,
        default_limit: Option<i64>,
        clamped_limit: Option<i64>,
    ) {
        let served = match self.query.get(limit_param) {
            None => default_limit,
            Some(sent) => clamped_limit.filter(|clamped| {
                sent.as_i64().is_some_and(|sent_limit| {
                    sent_limit > *clamped && sent_limit <= MAX_SAFE_INTEGER
                })
            }),
        };

        if let Some(served) = served {
            self.query
                .insert(limit_param.to_owned(), Value::from(served));
        }
    }

    /// Whether the contract declares that header as one text, sent or not.
    pub(crate) fn declares_text_header(&self, name: &str) -> bool {
        self.header_rules.iter().any(|rule| {
            rule.name.eq_ignore_ascii_case(name)
                && rule.decoding == WireDecoding::One(ScalarDecoding::Text)
        })
    }

    /// Replaces the value of a declared header, and says whether the contract declares it as one text.
    pub(crate) fn replace_text_header(&mut self, name: &str, text: &str) -> bool {
        if !self.declares_text_header(name) {
            return false;
        }

        for (sent_name, value) in &mut self.headers {
            if sent_name.eq_ignore_ascii_case(name) {
                *value = Value::from(text);
            }
        }

        true
    }

    /// The body; none when none was sent, which differs from a `null` one.
    #[must_use]
    pub fn body(&self) -> Option<&Value> {
        self.body.as_ref().map(|body| &body.value)
    }

    /// The bytes a signature covers, when the contract keeps them and a body was sent.
    #[must_use]
    pub fn raw_body(&self) -> Option<&[u8]> {
        self.body.as_ref()?.raw.as_deref()
    }
}

impl fmt::Debug for DecodedRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DecodedRequest")
            .finish_non_exhaustive()
    }
}

/// Why step 1 refuses a request.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RequestRefusal {
    /// The path is not the operation's: the 404 of an unknown route.
    UnknownRoute,
    /// The body is over the contract's limit: the 413.
    PayloadTooLarge {
        /// The contract's limit.
        limit_bytes: usize,
    },
    /// A media type, a charset or a content coding the operation does not read: the 415.
    UnsupportedMediaType,
    /// A path parameter or a body that cannot be read at all: the 400 of an invalid request.
    Malformed(Issue),
}

impl fmt::Display for RequestRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownRoute => formatter.write_str("no operation has this path"),
            Self::PayloadTooLarge { limit_bytes } => {
                write!(formatter, "the body is over {limit_bytes} bytes")
            }
            Self::UnsupportedMediaType => {
                formatter.write_str("the media type of the body is not supported")
            }
            Self::Malformed(issue) => write!(
                formatter,
                "the {} cannot be read at '{}'",
                issue.part.as_str(),
                issue.pointer
            ),
        }
    }
}

impl Error for RequestRefusal {}
