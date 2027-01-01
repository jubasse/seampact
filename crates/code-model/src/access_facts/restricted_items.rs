//! A right on a member of each item of a list or a map of the request, which no boundary looks for yet.

use seampact_ir::FieldRight;
use seampact_plan::server_forms::{Delivery, OPERATION_FIX, Refusals};
use seampact_target::IrLocation;

use super::held_members::EACH_VALUE;

/// Refuses the right of the input field right at `at` when its pointer goes through each item of a list or a map;
/// true when it is refused.
pub fn refuse_restricted_items(
    field_right: &FieldRight,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> bool {
    if !field_right.pointer.split('/').any(|key| key == EACH_VALUE) {
        return false;
    }

    refusals.waiting_with_fix(
        "fieldRight.pointer.items",
        "A right on a member of each item of a list or a map of the request",
        &at.below(&["pointer"]),
        Delivery::LaterRelease,
        OPERATION_FIX,
    );

    true
}
