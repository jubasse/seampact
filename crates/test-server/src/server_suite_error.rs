//! The error of the server suite.

use camino::Utf8PathBuf;
use seampact_json::JsonReadError;
use seampact_test_harness::{HarnessError, SuiteProfile};

use crate::request_signature::STRIPE_V1_SCHEME;

/// Why a run or a step cannot go on.
#[derive(Debug, thiserror::Error)]
pub enum ServerSuiteError {
    /// A signature scheme the runner does not compute.
    #[error("unknown signature scheme '{scheme}'; the runner signs with '{STRIPE_V1_SCHEME}'")]
    UnknownSignatureScheme {
        /// The scheme the case names.
        scheme: String,
    },
    /// A signing key the digest refuses.
    #[error("cannot sign with the secret: {0}")]
    SigningKey(hmac::digest::InvalidLength),
    /// The boot profile starts the app itself.
    #[error("the boot profile sends no request; a boot run checks its cases")]
    BootProfile,
    /// Cases that do not run in the profile of the run.
    #[error("the cases {} do not run in the '{profile}' profile", ids.join(", "))]
    ForeignCases {
        /// The case ids.
        ids: Vec<String>,
        /// The profile of the run.
        profile: SuiteProfile,
    },
    /// A pack profile run without the reader of its format.
    #[error("the '{profile}' profile reads responses through a format reader")]
    ReaderMissing {
        /// The profile of the run.
        profile: SuiteProfile,
    },
    /// A reader given to a profile that is no pack's.
    #[error("the '{profile}' profile reads bare responses and takes no format reader")]
    ReaderMisplaced {
        /// The profile of the run.
        profile: SuiteProfile,
    },
    /// A refusal of a case the run does not hold, so a stale refusal is removed.
    #[error("refusals name cases this run does not hold: {}", ids.join(", "))]
    UnknownRefusals {
        /// The case ids.
        ids: Vec<String>,
    },
    /// An `--expectations` file holding another member or another kind of value.
    #[error("{path}: {source}")]
    ExpectationsRefused {
        /// The file.
        path: Utf8PathBuf,
        /// What it holds, and where.
        source: JsonReadError,
    },
    /// A command that starts no app.
    #[error("the app command '{program}' cannot run: {source}")]
    AppNotRun {
        /// The program of the command.
        program: String,
        /// Why it cannot run.
        source: std::io::Error,
    },
    /// A started app whose process cannot be watched or stopped.
    #[error("cannot follow the app process: {0}")]
    AppProcess(std::io::Error),
    /// A variant app that never served.
    #[error("the '{variant}' app {problem}; output: {output}")]
    VariantAppNotServing {
        /// The variant the app was started as.
        variant: &'static str,
        /// What it did instead.
        problem: String,
        /// The end of what it wrote.
        output: String,
    },
    /// A boot run given a case without a boot expectation.
    #[error("the case '{id}' holds no boot expectation")]
    NotABootCase {
        /// The case id.
        id: String,
    },
    /// A case or a report the harness refuses.
    #[error(transparent)]
    Harness(#[from] HarnessError),
}
