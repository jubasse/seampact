//! Why a step could not be run, reported as a failure of its case.

use seampact_test_harness::HarnessError;

use crate::server_suite_error::ServerSuiteError;

/// The problem of a step or of a control route, its message a failure of the case.
#[derive(Debug, thiserror::Error)]
pub(crate) enum StepError {
    /// A placeholder no variable answers.
    #[error(transparent)]
    Placeholder(#[from] HarnessError),
    /// A signature the runner cannot compute.
    #[error(transparent)]
    Signature(#[from] ServerSuiteError),
    /// A request or response the transport refused.
    #[error("{method} {url} failed: {cause}")]
    Transport {
        /// The method.
        method: String,
        /// The URL.
        url: String,
        /// Why it failed.
        cause: ureq::Error,
    },
    /// A request the HTTP library cannot build.
    #[error("cannot build the request {method} {url}: {cause}")]
    Request {
        /// The method.
        method: String,
        /// The URL.
        url: String,
        /// What the library refused.
        cause: ureq::http::Error,
    },
    /// A URL that does not parse.
    #[error("'{url}' is not a URL: {cause}")]
    Url {
        /// The text.
        url: String,
        /// Why it is none.
        cause: url::ParseError,
    },
    /// A path filled from a response that would leave the server under test.
    #[error(
        "the path '{path}' fills to '{filled}', which does not start with one '/' and is not a \
         link on the target; the suite only sends a path of the target"
    )]
    PathOffTarget {
        /// The path the case writes.
        path: String,
        /// What it fills to.
        filled: String,
    },
    /// A body the runner cannot compress.
    #[error("cannot compress the request body: {0}")]
    Compression(std::io::Error),
    /// A control route answering something else than it should.
    #[error("{0}")]
    ControlRoute(String),
}
