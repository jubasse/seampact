//! The error of the harness.

use camino::Utf8PathBuf;
use seampact_json::JsonReadError;

/// Why a case or a cases directory is refused.
#[derive(Debug, thiserror::Error)]
pub enum HarnessError {
    /// A case file that does not follow the format.
    #[error("{case_source} at '{}': {}", fault.pointer, fault.reason)]
    Case {
        /// What names the case file in the message.
        case_source: String,
        /// The fault, with the JSON pointer of the member.
        fault: JsonReadError,
    },
    /// A cases directory or a case file that cannot be read.
    #[error("cannot read {path}: {cause}")]
    Unreadable {
        /// The directory or file.
        path: Utf8PathBuf,
        /// Why the read failed.
        cause: std::io::Error,
    },
    /// A case file that is not JSON.
    #[error("{path} is not JSON: {cause}")]
    NotJson {
        /// The case file.
        path: Utf8PathBuf,
        /// Where the parse stopped.
        cause: serde_json::Error,
    },
    /// A cases directory holding something else than case files.
    #[error("{directory} holds {}; a cases directory holds only <id>.json files", names.join(", "))]
    StrayFiles {
        /// The cases directory.
        directory: Utf8PathBuf,
        /// The other entries, sorted.
        names: Vec<String>,
    },
    /// A case file whose name is not its case's id.
    #[error("{path} holds the case '{id}'; name the file after its id")]
    MisnamedCase {
        /// The case file.
        path: Utf8PathBuf,
        /// The id the file holds.
        id: String,
    },
}
