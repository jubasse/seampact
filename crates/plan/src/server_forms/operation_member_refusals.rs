//! The members of one operation a native target refuses by name: those a release of the target
//! still lists, and those no reference contract carries.

use seampact_ir::{Operation, RELATIONSHIPS_FEATURE};
use seampact_target::IrLocation;

use super::pending_form::arrival_of;
use super::{Delivery, FormRelease, OPERATION_FIX, PendingForm, Refusals};

/// Refuses each member of `operation` whose form `releases` lists, and answers whether it refused none.
pub fn refuse_waiting_members(
    releases: &[FormRelease],
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> bool {
    let deadline_member = if operation.budget_ms.is_some() {
        "budgetMs"
    } else {
        "deadlineHeader"
    };
    let waiting = [
        (
            PendingForm::Paging,
            "paging",
            operation.paging.is_some(),
            "Paging",
            "paging",
        ),
        (
            PendingForm::Idempotency,
            "idempotency",
            operation.idempotency.is_some(),
            "Idempotency",
            "idempotency",
        ),
        (
            PendingForm::Cache,
            "cache",
            operation.cache.is_some(),
            "Cache and ETag headers",
            "cache",
        ),
        (
            PendingForm::Deadline,
            "deadline",
            operation.budget_ms.is_some() || operation.deadline_header.is_some(),
            "A deadline budget",
            deadline_member,
        ),
        (
            PendingForm::Relays,
            "relays",
            operation.relays.is_some(),
            "A relayed operation",
            "relays",
        ),
    ];
    let mut has_none = true;

    for (form, code, is_present, description, member) in waiting {
        if let (true, Some(arrival)) = (is_present, arrival_of(releases, form)) {
            refusals.pending(
                code,
                description,
                &at.below(&[member]),
                arrival,
                OPERATION_FIX,
            );
            has_none = false;
        }
    }

    has_none
}

/// Refuses each member of `operation` no boundary runtime of the reference contract runs, and answers
/// whether it refused none.
pub fn refuse_after_one_zero_members(
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> bool {
    let members = [
        (
            "principalRequires",
            !operation.principal_requires.is_empty(),
            "A principal requirement",
        ),
        (
            "upstream",
            !operation.upstream.is_empty(),
            "An upstream service call",
        ),
        (
            "features",
            operation
                .features
                .iter()
                .any(|feature| feature.as_str() != RELATIONSHIPS_FEATURE),
            "An operation feature",
        ),
        (
            "degradable",
            operation.degradable.is_some(),
            "A degradable operation",
        ),
    ];
    let mut has_none = true;

    for (member, is_present, description) in members {
        if is_present {
            refusals.waiting(
                member,
                description,
                &at.below(&[member]),
                Delivery::AfterOneZero,
            );
            has_none = false;
        }
    }

    has_none
}

/// Refuses a list of `operation` filtered by a right, and answers whether it has none.
pub fn refuse_filtered_list(
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> bool {
    if operation.filtered_by.is_none() {
        return true;
    }

    refusals.waiting(
        "filteredBy",
        "A list filtered by a right",
        &at.below(&["filteredBy"]),
        Delivery::Consumer,
    );

    false
}

/// Refuses the principal bindings of `operation`, which only the Go targets write, and answers whether it has none.
pub fn refuse_principal_bindings(
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> bool {
    if operation.bindings.is_empty() {
        return true;
    }

    refusals.waiting(
        "bindings",
        "A principal binding",
        &at.below(&["bindings"]),
        Delivery::AfterOneZero,
    );

    false
}

/// Refuses a list of `operation` filtered by a right, and answers whether it has none.
pub fn refuse_filtered_list(
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> bool {
    if operation.filtered_by.is_none() {
        return true;
    }

    refusals.waiting(
        "filteredBy",
        "A list filtered by a right",
        &at.below(&["filteredBy"]),
        Delivery::Consumer,
    );

    false
}
