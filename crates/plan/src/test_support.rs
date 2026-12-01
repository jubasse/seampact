//! What the plan's unit tests share: the reference IR and the check of a stub's failure.

use seampact_ir::ContractIr;
use seampact_target::TargetFailure;

/// The IR of the reference contract, as the compiler writes it.
pub(crate) fn reference_ir() -> ContractIr {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/expected/reference/ir/tasks.json"
    ))
    .unwrap();

    ContractIr::from_json_text(&text).unwrap()
}

/// Checks that `failure` is the internal failure a stub of the TypeScript `function` answers.
pub(crate) fn assert_not_ported(failure: &TargetFailure, function: &str) {
    let TargetFailure::Internal(error) = failure else {
        panic!("expected an internal failure, got {failure:?}");
    };

    assert!(
        error.what().starts_with(function),
        "{function}: {}",
        error.what()
    );
}
