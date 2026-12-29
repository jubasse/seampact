//! A request of axum, as the runtime reads it.

use std::error::Error;
use std::iter;

use axum::body::{Body, to_bytes};
use axum::extract::NestedPath;
use axum::http::HeaderMap;
use axum::http::request::Parts;
use http_body_util::LengthLimitError;
use seampact_runtime::{
    DecodedRequest, Failure, Headers, Issue, RequestContract, RequestHead, RequestPart,
    RequestRefusal,
};

/// The rule a body that ends too early breaks, as on every seampact server.
const UNREADABLE_RULE: &str = "type";

/// The header fields of a request, their values as the bytes received.
#[must_use]
pub fn request_headers(fields: &HeaderMap) -> Headers {
    fields
        .iter()
        .map(|(name, value)| (name, value.as_bytes()))
        .collect()
}

/// Decodes a request, its path and query as the client sent them, its body never read past the contract's limit.
///
/// The headers are those [`request_headers`] gives for the same request. A body the operation does not declare is not
/// read, nor is one whose declared length is over the limit.
///
/// # Errors
///
/// The refusal of the request: the 413 of a body over the limit, before or after it is decompressed, and the refusal
/// of one that cannot be decoded or whose client left before its end included. Under `Router::nest`, which cuts the
/// path, an unexpected failure that says to use `merge`.
pub async fn read_request(
    contract: &RequestContract,
    parts: &Parts,
    headers: &Headers,
    body: Body,
) -> Result<DecodedRequest, Failure> {
    let head = open_request(contract, parts, headers)?;

    read_body(head, body).await
}

fn open_request(
    contract: &RequestContract,
    parts: &Parts,
    headers: &Headers,
) -> Result<RequestHead, Failure> {
    if let Some(nested_path) = parts.extensions.get::<NestedPath>() {
        return Err(nested_router(nested_path.as_str()));
    }

    let raw_query = parts.uri.query().unwrap_or_default();

    contract
        .open(parts.uri.path(), raw_query, headers)
        .map_err(Failure::from)
}

fn nested_router(prefix: &str) -> Failure {
    Failure::unexpected(format!(
        "the generated router is nested under '{prefix}', which hides the start of the path; add it with \
         `Router::merge` and write the prefix in the `mount` of its entry"
    ))
}

async fn read_body(head: RequestHead, body: Body) -> Result<DecodedRequest, Failure> {
    let Some(limit_bytes) = head.body_limit_bytes() else {
        return head.decode_body(&[]).map_err(Failure::from);
    };

    let encoded_body = to_bytes(body, limit_bytes)
        .await
        .map_err(|error| read_refusal(&error, limit_bytes))?;

    head.decode_body(&encoded_body).map_err(Failure::from)
}

/// Any other error than a limit is a client that left or that cut its chunks badly.
fn read_refusal(error: &axum::Error, limit_bytes: usize) -> RequestRefusal {
    if is_over_limit(error) {
        return RequestRefusal::PayloadTooLarge { limit_bytes };
    }

    RequestRefusal::Malformed(Issue::new(RequestPart::Body, "", UNREADABLE_RULE))
}

/// The limit of `to_bytes` is the direct source of its error, the one of a layer of the app a deeper one.
fn is_over_limit(error: &axum::Error) -> bool {
    iter::successors(error.source(), |&cause| cause.source())
        .any(<dyn Error>::is::<LengthLimitError>)
}
