//! What `seampact test client` and `seampact test server` share.
//!
//! [`CaseHeader`] is the part of a case file both suites read the same way; [`read_case_files`]
//! reads a cases directory. A caller reads its own body members with [`object_at`] and its
//! siblings, so every fault names its JSON pointer.

mod case_files;
mod case_header;
mod harness_error;
mod member_readers;
mod placeholders;
mod scoped_check;
mod suite_profile;
mod target_variant;
mod utc_instant;

pub use case_files::{CaseFile, read_case_files};
pub use case_header::CaseHeader;
pub use harness_error::HarnessError;
pub use member_readers::{
    NamePattern, array_at, matching_at, object_at, status_at, string_at, string_map_at,
};
pub use placeholders::{Placeholders, is_whole_placeholder};
pub use scoped_check::ScopedCheck;
pub use suite_profile::SuiteProfile;
pub use target_variant::base_target_of;
