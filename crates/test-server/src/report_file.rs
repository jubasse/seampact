//! Where the report of a profile is written.

use camino::{Utf8Path, Utf8PathBuf};
use seampact_test_harness::SuiteProfile;

/// The report file of `profile` in `directory`: `http-suite-pack-spring.json` for `pack:spring`.
///
/// The colon becomes a dash: CI artifact uploads refuse a colon in a file name.
#[must_use]
pub fn report_file_of(directory: &Utf8Path, profile: &SuiteProfile) -> Utf8PathBuf {
    let file_profile = profile.to_string().replace(':', "-");

    directory.join(format!("http-suite-{file_profile}.json"))
}
