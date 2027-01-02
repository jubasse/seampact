//! The reply of the boundary, whatever the framework that sends it.

use std::fmt;

use crate::headers::Headers;

/// The first status that is an error of the request, and the first that is one of the server.
pub(crate) const CLIENT_ERROR_STATUS: u16 = 400;
pub(crate) const SERVER_ERROR_STATUS: u16 = 500;

/// What a cache updates from a 304, so that a 304 keeps it when the 200 has it (RFC 9110, 15.4.5).
const KEPT_BY_NOT_MODIFIED: [&str; 3] = ["vary", "content-location", "expires"];

/// A reply ready to send: its status, its header fields and the bytes of its body.
///
/// `Debug` shows neither the body nor the value of a header.
#[derive(Clone, PartialEq, Eq)]
#[must_use]
pub struct Reply {
    status: u16,
    headers: Headers,
    body: Vec<u8>,
    /// How many of the last header fields the paging style wrote.
    page_header_count: usize,
}

impl Reply {
    pub(crate) const fn new(status: u16, headers: Headers, body: Vec<u8>) -> Self {
        Self {
            status,
            headers,
            body,
            page_header_count: 0,
        }
    }

    /// The same, whose last `page_header_count` header fields are those of its page.
    pub(crate) const fn with_page_headers(mut self, page_header_count: usize) -> Self {
        self.page_header_count = page_header_count;

        self
    }

    /// The header fields of the reply a 304 keeps: those of its page, and of the others the ones a cache updates.
    pub(crate) fn not_modified_headers(&self) -> impl Iterator<Item = (&str, &[u8])> {
        let fields = self.headers.iter();
        let first_of_page = fields.len().saturating_sub(self.page_header_count);

        fields
            .enumerate()
            .filter(move |&(place, (name, _))| {
                place >= first_of_page || KEPT_BY_NOT_MODIFIED.contains(&name)
            })
            .map(|(_, field)| field)
    }

    /// The HTTP status.
    #[must_use]
    pub const fn status(&self) -> u16 {
        self.status
    }

    /// The header fields, in the order they are sent.
    #[must_use]
    pub const fn headers(&self) -> &Headers {
        &self.headers
    }

    /// The bytes of the body, empty when the reply has none.
    #[must_use]
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// The status, the header fields and the body, to build the framework's own reply.
    #[must_use]
    pub fn into_parts(self) -> (u16, Headers, Vec<u8>) {
        (self.status, self.headers, self.body)
    }
}

impl fmt::Debug for Reply {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Reply")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .finish_non_exhaustive()
    }
}
