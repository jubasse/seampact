//! A panic of the app's code, as a failure of its request.

use std::any::Any;
use std::panic::AssertUnwindSafe;

use futures_util::FutureExt;
use seampact_runtime::Failure;

/// Awaits a step of the app, such as its handler or a hook, and turns a panic into the api's 500.
///
/// Give it an `async` block that makes the call, so a panic before the first `await` is caught too. An app built
/// with `panic = "abort"` still ends at the panic.
///
/// # Errors
///
/// An unexpected failure with the message of the panic.
pub async fn catch_panic<Answer>(step: impl Future<Output = Answer>) -> Result<Answer, Failure> {
    // Only values of this request are dropped half-changed: what the app shares between requests is behind its own
    // locks, as under axum alone.
    AssertUnwindSafe(step)
        .catch_unwind()
        .await
        .map_err(|payload| panicked(&*payload))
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
