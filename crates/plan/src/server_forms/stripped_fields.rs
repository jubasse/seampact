//! The input members the contract removes when their right is denied, which no server written in Go or Rust does yet.

use seampact_ir::{InputPolicy, Operation};
use seampact_target::IrLocation;

use crate::server_forms::{Delivery, Refusals};

/// The form of the refusal of an input member removed when its right is denied.
const STRIPPED_FIELD_FORM: &str = "fieldRight.inputPolicy.strip";

/// Refuses by name each input member of the operation that a denied right removes, and a policy this version lacks.
pub fn refuse_stripped_fields(operation: &Operation, at: &IrLocation, refusals: &mut Refusals) {
    for (index, field_right) in operation.field_rights.iter().enumerate() {
        let policy_at = at.below_index("fieldRights", index).below(&["inputPolicy"]);

        match &field_right.input_policy {
            Some(InputPolicy::Strip) => refusals.waiting(
                STRIPPED_FIELD_FORM,
                "An input member removed when its right is denied",
                &policy_at,
                Delivery::Consumer,
            ),
            Some(InputPolicy::Unknown(unknown)) => {
                refusals.unknown_value(&policy_at, unknown.as_str());
            }
            Some(InputPolicy::Reject) | None => {}
        }
    }
}
