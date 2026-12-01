//! What the plan's unit tests share: the reference IR.

use seampact_ir::ContractIr;

/// The IR of the reference contract, as the compiler writes it.
pub(crate) fn reference_ir() -> ContractIr {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/expected/reference/ir/tasks.json"
    ))
    .unwrap();

    ContractIr::from_json_text(&text).unwrap()
}
