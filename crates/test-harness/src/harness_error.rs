//! The error of the harness.

use camino::Utf8PathBuf;
use seampact_json::JsonReadError;

use crate::bare_response::BareShape;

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
    /// A placeholder no variable or generator answers.
    #[error(
        "no value for '{{{{{name}}}}}'; known names: {}, and the generators uuid:<label>, \
         deadline:<ms>, filler:<length>",
        known.join(", ")
    )]
    UnknownPlaceholder {
        /// What the placeholder holds.
        name: String,
        /// The variable names of the scope, sorted.
        known: Vec<String>,
    },
    /// A generator whose argument is no whole number.
    #[error("'{{{{{placeholder}}}}}' needs a whole number of {unit}")]
    PlaceholderArgument {
        /// The generator and its argument.
        placeholder: String,
        /// What the number counts.
        unit: &'static str,
    },
    /// A generator whose argument is too large.
    #[error("'{{{{{placeholder}}}}}' is out of range: {limit}")]
    PlaceholderRange {
        /// The generator and its argument.
        placeholder: String,
        /// The bound it passes.
        limit: &'static str,
    },
    /// A wire format a response cannot be read back from.
    #[error("format '{format_id}', {place}: {reason}")]
    UnreadableTemplate {
        /// The format.
        format_id: String,
        /// The shape, or `error`.
        place: String,
        /// What cannot be read back.
        reason: String,
    },
    /// A response a format cannot write so that a reader gets it back.
    #[error("format '{format_id}' cannot write this {shape}: {reason}")]
    UnwritableResponse {
        /// The format.
        format_id: String,
        /// What the value is.
        shape: BareShape,
        /// What the format cannot carry.
        reason: String,
    },
    /// A pack that has no profile the suites can read.
    #[error("pack '{package_name}' {reason}")]
    UnreadablePack {
        /// The pack's package.
        package_name: String,
        /// Why it has none.
        reason: String,
    },
    /// A report that cannot be written.
    #[error("cannot write the report to {path}: {source}")]
    ReportNotWritten {
        /// The report file.
        path: Utf8PathBuf,
        /// What the system refused.
        source: std::io::Error,
    },
    /// The system gave no random bytes.
    #[error("no random bytes for a uuid: {0}")]
    NoRandomness(getrandom::Error),
}
