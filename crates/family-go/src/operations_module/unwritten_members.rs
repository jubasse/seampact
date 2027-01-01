//! The members of the contract the family writes nothing of, refused by name.

use seampact_ir::{ContractIr, Operation};
use seampact_plan::server_forms::{
    Delivery, FormArrival, FormRelease, PendingForm, Refusals, refuse_after_one_zero_members,
    refuse_api_members, refuse_filtered_list, refuse_waiting_members,
};
use seampact_target::IrLocation;

/// The forms the family has no step for yet, each arriving as on the axum target.
const WAITING_FORMS: [FormRelease; 3] = [
    FormRelease {
        form: PendingForm::AbsoluteUrls,
        arrival: FormArrival::Later(Delivery::LaterRelease),
    },
    FormRelease {
        form: PendingForm::Relays,
        arrival: FormArrival::Later(Delivery::LaterRelease),
    },
    FormRelease {
        form: PendingForm::Deadline,
        arrival: FormArrival::Later(Delivery::Consumer),
    },
];

/// Refuses the members of the api the family writes nothing of.
pub(super) fn refuse_unwritten_api_members(ir: &ContractIr, refusals: &mut Refusals) {
    refuse_api_members(ir, &WAITING_FORMS, refusals);
}

/// Refuses the members of `operation` the family writes nothing of.
pub(super) fn refuse_unwritten_members(
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) {
    refuse_filtered_list(operation, at, refusals);
    refuse_waiting_members(&WAITING_FORMS, operation, at, refusals);
    refuse_after_one_zero_members(operation, at, refusals);
}
