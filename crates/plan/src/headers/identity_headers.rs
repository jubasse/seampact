//! The identity headers of an operation (grammar section 9), split by side.
//!
//! A request header reaches the handler, which owes its check (`identity.headers.handler`
//! warning). A response header has no value a handler can write: a reply carries only a body, so
//! the boundary would drop it, and it is refused by name instead.

use seampact_ir::{HeaderId, IdentityId};

/// The identity headers of an operation whose access names an identity with headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationIdentityHeaders {
    /// The identity the operation's access names.
    pub identity_id: IdentityId,
    /// How many of the identity's header uses the request carries.
    pub request_side_uses: usize,
    /// The headers the server would write on the operation's responses, in the identity's order.
    pub response_side: Vec<ResponseSideHeader>,
}

/// An identity header the server would write on a response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseSideHeader {
    /// The header's declaration.
    pub header_id: HeaderId,
    /// The name it is written under: a version token's `response` name, otherwise its own.
    pub name: String,
}
