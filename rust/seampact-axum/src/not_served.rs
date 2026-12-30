//! The answers to a request no operation serves: another method on the path of one, or a path under the api's prefixes.

use std::error::Error;
use std::future;

use axum::extract::Request;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::MethodRouter;
use seampact_runtime::{ApiContract, OperationContract, log_unexpected_error};

use crate::reply::{into_response, respond};

/// The router of the path of `operation`, to which each method the path serves is added.
///
/// Any other method gets the path's 404, with the methods it serves in `Allow`.
pub fn method_router<S>(operation: &'static OperationContract) -> MethodRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    MethodRouter::new().fallback(move |request: Request| {
        let (parts, _) = request.into_parts();
        let reply = Ok(operation.method_not_served());

        future::ready(respond(operation, &parts, reply, log_unexpected_error))
    })
}

/// The 404 of a path under the prefixes of `api` that no route serves; none for a path of the app.
#[must_use]
pub fn not_served(api: &ApiContract, uri: &Uri) -> Option<Response> {
    let reply = api.not_served(uri.path())?;

    Some(into_response(reply).unwrap_or_else(|failure| {
        let cause: &(dyn Error + 'static) = &failure;

        tracing::error!(
            error = cause,
            "the 404 of a path the api does not serve cannot be sent, and becomes an empty 500"
        );

        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }))
}
