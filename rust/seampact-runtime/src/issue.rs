//! What a request got wrong, as the 400 of the contract reports it.

use std::borrow::Cow;

/// The part of a request an issue is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RequestPart {
    /// A path parameter.
    Path,
    /// A query parameter.
    Query,
    /// A header.
    Headers,
    /// The body.
    Body,
}

impl RequestPart {
    /// The part as an issue names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Query => "query",
            Self::Headers => "headers",
            Self::Body => "body",
        }
    }
}

/// One rule of the contract a request breaks. It never holds the value sent.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Issue {
    /// The part of the request.
    pub part: RequestPart,
    /// The JSON Pointer of the value inside that part, empty for the whole of it.
    pub pointer: String,
    /// The rule broken, as the contract names it.
    pub rule: Cow<'static, str>,
}

impl Issue {
    /// An issue about the value at a JSON Pointer.
    #[must_use]
    pub fn new(
        part: RequestPart,
        pointer: impl Into<String>,
        rule: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            part,
            pointer: pointer.into(),
            rule: rule.into(),
        }
    }
}
