//! The framework-neutral steps the seampact Rust server targets run around an app's handlers.
//!
//! The code `seampact generate` writes into an app calls this crate, through the adapter crate of
//! its framework. Every step is synchronous and names no framework.

mod canonical_json;
mod content_coding;
mod digest;
mod headers;
mod issue;
mod json_number;
mod method;
mod parameter;
mod path_template;
mod query;
mod request;
mod request_body;
mod strict_json;

pub use digest::{
    IdempotencyKeyParts, idempotency_key, request_fingerprint, strong_etag, throttle_key,
};
pub use headers::Headers;
pub use issue::{Issue, RequestPart};
pub use method::Method;
pub use parameter::{ParameterRule, ScalarDecoding, WireDecoding};
pub use path_template::{PathSegment, PathTemplate, is_under_base_path};
pub use request::{DecodedRequest, RequestContract, RequestHead, RequestRefusal};
pub use request_body::{BodyContract, RawBody};
