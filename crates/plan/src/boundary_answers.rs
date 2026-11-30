//! The responses a generated boundary answers itself, and the media type of a JSON body.

use seampact_ir::{Response, derivation_ids::CACHE_ETAG};

/// The media type of a JSON request or response body.
pub const JSON_MEDIA_TYPE: &str = "application/json";

/// Whether the boundary answers `response` itself rather than the handler: the 304 that
/// `cache.etag` derives.
#[must_use]
pub fn is_answered_by_boundary(response: &Response) -> bool {
    response
        .derived_from
        .as_ref()
        .is_some_and(|derived| derived.derivation == CACHE_ETAG)
}
