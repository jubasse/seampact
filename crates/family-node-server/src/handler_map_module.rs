//! The handler map module of an api.

use seampact_ir::ContractIr;

const NO_BODY_LIMIT: i64 = 0;

/// The largest request body limit of an operation of `ir`, in bytes; 0 when none takes a body.
#[must_use]
pub fn largest_body_limit(ir: &ContractIr) -> i64 {
    ir.operations
        .iter()
        .map(|operation| {
            operation
                .input
                .as_ref()
                .map_or(NO_BODY_LIMIT, |input| input.body_limit_bytes)
        })
        .fold(NO_BODY_LIMIT, i64::max)
}
