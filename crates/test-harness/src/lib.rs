//! What `seampact test client` and `seampact test server` share.
//!
//! A [`FormatWriter`] writes a bare response as a wire format does, and a [`SuiteReport`] holds
//! the results of a run.
//!
//! [`CaseHeader`] is the part of a case file both suites read the same way; [`read_case_files`]
//! reads a cases directory. A caller reads its own body members with [`object_at`] and its
//! siblings, so every fault names its JSON pointer. [`Placeholders`] fills a case's `{{...}}`
//! and [`FormatReader`] reads a response of a wire format back into bare terms. A [`PackProfile`]
//! picks the format, paging style and request names of a convention pack.

mod bare_response;
mod case_files;
mod case_header;
mod format_reader;
mod format_writer;
mod harness_error;
mod header_check;
mod member_readers;
mod operation_match;
mod pack_profile;
mod placeholders;
mod readable_template;
mod scoped_check;
mod strict_equality;
mod suite_profile;
mod suite_report;
mod target_variant;
mod template_inversion;
mod template_rendering;
mod utc_instant;

pub use bare_response::{BareResponse, BareShape, WrittenResponse};
pub use case_files::{CaseFile, read_case_files};
pub use case_header::CaseHeader;
pub use format_reader::{FormatReader, ReadBody};
pub use format_writer::FormatWriter;
pub use harness_error::HarnessError;
pub use header_check::{HeaderCheck, HeaderPattern, header_checks_at, header_map_at};
pub use member_readers::{
    NamePattern, array_at, matching_at, object_at, status_at, string_at, string_map_at,
};
pub use operation_match::SentRequest;
pub use pack_profile::{CaseRequest, PackProfile, REFERENCE_LIMIT, RenamedRequest};
pub use placeholders::{Placeholders, is_whole_placeholder};
pub use scoped_check::ScopedCheck;
pub use suite_profile::SuiteProfile;
pub use suite_report::{CaseOutcome, CaseResult, SuiteReport};
pub use target_variant::base_target_of;
