//! The headers a server plans from the IR: an operation's identity headers, the header params an
//! idempotency fingerprint digests and the response headers written from a response's own IR
//! headers.

mod identity_headers;
mod response_headers;

pub use identity_headers::{OperationIdentityHeaders, ResponseSideHeader};
pub use response_headers::{ResponseHeaderEntry, response_header_entries};
