//! The error of the server suite.

use crate::request_signature::STRIPE_V1_SCHEME;

/// Why a step cannot be run.
#[derive(Debug, thiserror::Error)]
pub enum ServerSuiteError {
    /// A signature scheme the runner does not compute.
    #[error("unknown signature scheme '{scheme}'; the runner signs with '{STRIPE_V1_SCHEME}'")]
    UnknownSignatureScheme {
        /// The scheme the case names.
        scheme: String,
    },
}
