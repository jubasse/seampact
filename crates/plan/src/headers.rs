//! The headers a server plans from the IR: an operation's identity headers, the header params an
//! idempotency fingerprint digests, the response headers written from a response's own IR
//! headers and the header of a version.

pub(crate) mod deprecation_semantic;
mod fingerprint_headers;
pub(crate) mod header_dates;
mod identity_headers;
mod response_headers;
pub(crate) mod same_origin;
mod version_header;

pub use fingerprint_headers::fingerprint_header_names;
pub use identity_headers::{
    OperationIdentityHeaders, ResponseSideHeader, identity_response_header_refusals,
    operation_identity_headers,
};
pub use response_headers::{ResponseHeaderEntry, response_header_entries};
pub use version_header::IF_MATCH_HEADER;
