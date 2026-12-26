//! A failure the contract does not declare, as the app's hook hears it.

use std::error::Error;
use std::fmt;

use crate::failure::BoxError;
use crate::operation::OperationContract;

/// What the hook `on_unexpected_error` receives once a request answers the api's 500.
///
/// `Debug` leaves the path out: the path of a signed link is a secret.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct UnexpectedError<'request> {
    /// The api's id.
    pub api: &'static str,
    /// The operation's id.
    pub operation: &'static str,
    /// The request's method.
    pub method: &'request str,
    /// The request's path as sent, without its query.
    pub path: &'request str,
    /// What failed. The reply never shows it.
    pub cause: &'request BoxError,
}

impl OperationContract {
    /// The cause of a [`FailureReply`](crate::FailureReply), with the request it ended.
    #[must_use]
    pub const fn unexpected_error<'request>(
        &self,
        method: &'request str,
        raw_path: &'request str,
        cause: &'request BoxError,
    ) -> UnexpectedError<'request> {
        UnexpectedError {
            api: self.api.id,
            operation: self.id,
            method,
            path: raw_path,
            cause,
        }
    }
}

impl fmt::Debug for UnexpectedError<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("UnexpectedError")
            .field("api", &self.api)
            .field("operation", &self.operation)
            .field("method", &self.method)
            .field("cause", self.cause)
            .finish_non_exhaustive()
    }
}

/// Logs the failure through `tracing`, its path left out. The hook does this until the app writes its own.
pub fn log_unexpected_error(error: UnexpectedError<'_>) {
    let cause: &(dyn Error + 'static) = error.cause.as_ref();

    tracing::error!(
        api = error.api,
        operation = error.operation,
        method = error.method,
        error = cause,
        "an unexpected failure ended a request, which answers the api's 500"
    );
}
