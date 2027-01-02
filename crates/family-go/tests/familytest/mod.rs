//! The generated files of `go/familytest`, held to what the crate writes.

use seampact_target_testing::{CommittedGoFiles, TestResult};

const FAMILYTEST: CommittedGoFiles = CommittedGoFiles {
    directory: concat!(env!("CARGO_MANIFEST_DIR"), "/../../go/familytest/generated"),
    update_variable: "UPDATE_GO_FAMILYTEST",
    writer_crate: "family-go",
};

/// Holds the file committed at `path`, below `generated`, to the Go `file`.
pub fn assert_committed(path: &str, file: &str) -> TestResult {
    FAMILYTEST.assert_committed(path, file)
}
