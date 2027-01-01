//! The `guest` mark of a route table's field rights: a server runtime hides every restricted output field without it
//! from a caller that has no principal.

use seampact_ir::{ContractIr, Direction, FieldRight, Operation};
use seampact_json::JsonValue;

/// Whether `field_right` is an output one of a right that is open to guests.
#[must_use]
pub fn is_guest_field_right(ir: &ContractIr, field_right: &FieldRight) -> bool {
    field_right.direction == Direction::Output
        && ir
            .rights
            .get(field_right.right.as_str())
            .is_some_and(|right| right.guest.is_some())
}

/// Sets `guest` on the guest field rights of `view`, the IR's JSON of `operation`, for a route table that is a copy of it.
pub fn mark_guest_field_rights(ir: &ContractIr, operation: &Operation, view: &mut JsonValue) {
    let JsonValue::Object(members) = view else {
        return;
    };
    let Some(JsonValue::Array(entries)) = members.get_mut("fieldRights") else {
        return;
    };

    for (field_right, entry) in operation.field_rights.iter().zip(entries) {
        if let JsonValue::Object(entry) = entry
            && is_guest_field_right(ir, field_right)
        {
            entry.insert("guest".to_owned(), JsonValue::Bool(true));
        }
    }
}
