//! A reply of the runtime, as axum sends it.

use std::panic::{self, AssertUnwindSafe};

use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use seampact_runtime::{
    BoxError, Failure, Headers, OperationContract, Reply, UnexpectedError, log_unexpected_error,
};

/// The response of axum with the same status, header fields and body.
///
/// # Errors
///
/// An unexpected failure when HTTP cannot carry the status or a header, which a reply read back from the app's
/// store may hold.
pub fn into_response(reply: Reply) -> Result<Response, Failure> {
    let (status, headers, body) = reply.into_parts();
    let status = StatusCode::from_u16(status).map_err(|_| {
        Failure::unexpected(format!(
            "the reply has the status {status}, which HTTP does not have"
        ))
    })?;

    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    *response.headers_mut() = header_map(&headers)?;

    Ok(response)
}

fn header_map(headers: &Headers) -> Result<HeaderMap, Failure> {
    let mut fields = HeaderMap::new();

    for (name, value) in headers {
        let field_name = HeaderName::try_from(name).map_err(|_| unsendable_header(name))?;
        let field_value = HeaderValue::from_bytes(value).map_err(|_| unsendable_header(name))?;

        fields.append(field_name, field_value);
    }

    Ok(fields)
}

/// Names the header without its value, which may be a credential.
fn unsendable_header(name: &str) -> Failure {
    Failure::unexpected(format!(
        "the reply has a '{name}' header HTTP cannot carry; remove the characters it forbids from its name or value"
    ))
}

/// The response that ends a request: its reply, or the one the contract gives its failure.
///
/// `on_unexpected_error` hears of a failure the contract does not declare. If it panics, the failure goes to the log.
pub fn respond(
    operation: &OperationContract,
    parts: &Parts,
    outcome: Result<Reply, Failure>,
    on_unexpected_error: impl FnOnce(UnexpectedError<'_>),
) -> Response {
    let failure = match outcome.and_then(into_response) {
        Ok(response) => return response,
        Err(failure) => failure,
    };
    let refusal = operation.failure_reply(failure);

    if let Some(cause) = &refusal.unexpected {
        report(
            unexpected_error(operation, parts, cause),
            on_unexpected_error,
        );
    }

    into_response(refusal.reply).unwrap_or_else(|failure| {
        if let Some(cause) = &operation.failure_reply(failure).unexpected {
            log_unexpected_error(unexpected_error(operation, parts, cause));
        }

        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    })
}

fn unexpected_error<'request>(
    operation: &OperationContract,
    parts: &'request Parts,
    cause: &'request BoxError,
) -> UnexpectedError<'request> {
    operation.unexpected_error(parts.method.as_str(), parts.uri.path(), cause)
}

fn report(error: UnexpectedError<'_>, on_unexpected_error: impl FnOnce(UnexpectedError<'_>)) {
    let hook = AssertUnwindSafe(|| on_unexpected_error(error));

    if panic::catch_unwind(hook).is_err() {
        log_unexpected_error(error);
    }
}
