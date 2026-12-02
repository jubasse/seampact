//! The forms of an operation the boundary leaves to the handler, as warnings.

use seampact_ir::{ContractIr, Operation};
use seampact_plan::headers::operation_identity_headers;
use seampact_target::{GenerateWarning, IrLocation, warn_left_to_handler};

use crate::operation_entries::concurrency_fix;

const OWNER_FIX: &str = "Scope the handler's reads and writes to the authenticated principal.";
const DEADLINE_FIX: &str =
    "Read the deadline header the boundary validated and stop the work when it passes.";
const SORT_KEYS_FIX: &str = "Order the page by the sort keys in the input, mapping each to a fixed column, never writing the client's string into the query; the boundary already refuses a key the operation does not declare.";
const IDENTITY_HEADERS_FIX: &str =
    "Read the identity headers the boundary validated in the handler.";

// One form of an operation the handler enforces, and where in the operation it is written.
struct HandlerForm {
    form: &'static str,
    description: String,
    is_present: bool,
    member: &'static str,
    fix: &'static str,
}

/// The warning of each form `operation` carries that the generated boundary does not enforce: the
/// version check, the caller ownership, the deadline, the sort keys and the identity headers.
#[must_use]
pub fn handler_forms(
    ir: &ContractIr,
    operation: &Operation,
    location: &IrLocation,
) -> Vec<GenerateWarning> {
    let identity_headers = operation_identity_headers(ir, operation);
    let identity_id = identity_headers
        .as_ref()
        .map_or("", |headers| headers.identity_id.as_str());
    let has_sort_keys = operation
        .paging
        .as_ref()
        .is_some_and(|paging| !paging.sort_keys.is_empty());
    let deadline_member = if operation.deadline_header.is_none() {
        "budgetMs"
    } else {
        "deadlineHeader"
    };
    let forms = [
        HandlerForm {
            form: "concurrency",
            description: "The version check".to_owned(),
            is_present: operation.concurrency.is_some(),
            member: "concurrency",
            fix: concurrency_fix(operation),
        },
        HandlerForm {
            form: "owner",
            description: "The caller ownership".to_owned(),
            is_present: operation.owner.is_some(),
            member: "owner",
            fix: OWNER_FIX,
        },
        HandlerForm {
            form: "deadline",
            description: "The request deadline".to_owned(),
            is_present: operation.deadline_header.is_some() || operation.budget_ms.is_some(),
            member: deadline_member,
            fix: DEADLINE_FIX,
        },
        HandlerForm {
            form: "paging.sortKeys",
            description: "The page order by the sort keys".to_owned(),
            is_present: has_sort_keys,
            member: "paging",
            fix: SORT_KEYS_FIX,
        },
        HandlerForm {
            form: "identity.headers",
            description: format!("The headers of the identity '{identity_id}'"),
            is_present: identity_headers
                .as_ref()
                .is_some_and(|headers| headers.request_side_uses > 0),
            member: "access",
            fix: IDENTITY_HEADERS_FIX,
        },
    ];

    forms
        .into_iter()
        .filter(|form| form.is_present)
        .map(|form| {
            warn_left_to_handler(
                form.form,
                &form.description,
                &location.below(&[form.member]),
                form.fix,
            )
        })
        .collect()
}
