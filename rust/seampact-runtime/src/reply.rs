//! The reply of the boundary, whatever the framework that sends it.

use std::fmt;

use crate::headers::Headers;

/// The first status that is an error of the request, and the first that is one of the server.
pub(crate) const CLIENT_ERROR_STATUS: u16 = 400;
pub(crate) const SERVER_ERROR_STATUS: u16 = 500;

/// A reply ready to send: its status, its header fields and the bytes of its body.
///
/// `Debug` shows neither the body nor the value of a header.
#[derive(Clone, PartialEq, Eq)]
#[must_use]
pub struct Reply {
    status: u16,
    headers: Headers,
    body: Vec<u8>,
}

impl Reply {
    pub(crate) const fn new(status: u16, headers: Headers, body: Vec<u8>) -> Self {
        Self {
            status,
            headers,
            body,
        }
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
