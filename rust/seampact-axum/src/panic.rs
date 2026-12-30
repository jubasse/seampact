//! A panic of the app's code, as a failure of its request.

use std::any::Any;
use std::panic::AssertUnwindSafe;

use futures_util::FutureExt;
use seampact_runtime::Failure;

/// Awaits the steps of a route, and turns a panic of the app's code into the api's 500.
///
/// Give it an `async` block that makes the calls, so a panic before the first `await` is caught too. An app built
/// with `panic = "abort"` still ends at the panic.
///
/// # Errors
///
/// The failure of the steps, or an unexpected one with the message of the panic.
pub async fn catch_panic<Answer>(
    steps: impl Future<Output = Result<Answer, Failure>>,
) -> Result<Answer, Failure> {
    // Only values of this request are dropped half-changed: what the app shares between requests is behind its own
    // locks, as under axum alone.
    AssertUnwindSafe(steps)
        .catch_unwind()
        .await
        .unwrap_or_else(|payload| Err(panicked(&*payload)))
}

fn panicked(payload: &(dyn Any + Send)) -> Failure {
    let message = payload
        .downcast_ref::<&'static str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str));

    match message {
        Some(message) => Failure::unexpected(format!("the app's code panicked: {message}")),
        None => Failure::unexpected("the app's code panicked with a value that is not a text"),
    }
}
