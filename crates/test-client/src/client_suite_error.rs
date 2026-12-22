use seampact_diagnostics::InternalError;
use seampact_test_harness::{HarnessError, SuiteProfile};

/// Why a run of the client suite cannot go on.
#[derive(Debug, thiserror::Error)]
pub enum ClientSuiteError {
    /// A profile whose reference contract the suite does not serve yet.
    #[error("the profile '{0}' is not served yet; run the 'default' profile")]
    UnservedProfile(SuiteProfile),
    /// The embedded reference contract does not compile.
    #[error("the reference contract does not compile: {0}")]
    ReferenceDiagnostics(String),
    /// The compiler failed on the embedded reference contract.
    #[error("the reference contract does not compile: {0}")]
    Compiler(#[from] InternalError),
    /// A case that calls an operation the reference contract does not have.
    #[error("the reference contract has no operation '{api}.{operation}'")]
    UnknownOperation {
        /// The api the case names.
        api: String,
        /// The operation the case names.
        operation: String,
    },
    /// An operation the reference contract gives no format to write with.
    #[error("the reference contract has no format '{format}' for '{api}.{operation}'")]
    UnknownFormat {
        /// The api.
        api: String,
        /// The operation.
        operation: String,
        /// The format the operation names.
        format: String,
    },
    /// A response of a case the operation's format cannot carry whole.
    #[error("'{api}.{operation}' cannot write this response: {reason}")]
    UnwritableResponse {
        /// The api.
        api: String,
        /// The operation.
        operation: String,
        /// What the format cannot carry.
        reason: String,
    },
    /// The fake server cannot listen on a local port.
    #[error("the fake server cannot listen: {0}")]
    Listen(std::io::Error),
    /// The thread of the fake server ended without its run.
    #[error("the fake server stopped before the run ended")]
    ServerStopped,
    /// A fault of the shared harness.
    #[error(transparent)]
    Harness(#[from] HarnessError),
}
