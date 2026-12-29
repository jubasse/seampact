//! The request as the app's hooks see it.

use std::fmt;

use axum::http::request::Parts;
use axum::http::{Extensions, HeaderMap, Method, Uri};

/// The request a hook is asked about: all of it but its body.
///
/// `Debug` shows the method only: a header may be a credential, and the path of a signed link is a secret.
#[derive(Clone, Copy)]
pub struct HookRequest<'request> {
    parts: &'request Parts,
}

impl<'request> HookRequest<'request> {
    /// The view of a request.
    #[must_use]
    pub const fn new(parts: &'request Parts) -> Self {
        Self { parts }
    }

    /// The method.
    #[must_use]
    pub const fn method(&self) -> &'request Method {
        &self.parts.method
    }

    /// The path and the query as the client sent them.
    #[must_use]
    pub const fn uri(&self) -> &'request Uri {
        &self.parts.uri
    }

    /// The header fields.
    #[must_use]
    pub const fn headers(&self) -> &'request HeaderMap {
        &self.parts.headers
    }

    /// What the layers of the app left on the request.
    #[must_use]
    pub const fn extensions(&self) -> &'request Extensions {
        &self.parts.extensions
    }
}

impl fmt::Debug for HookRequest<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HookRequest")
            .field("method", &self.parts.method)
            .finish_non_exhaustive()
    }
}
