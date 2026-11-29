//! The request headers a generated client fills on its own.
//!
//! The idempotency key of a derived policy and the deadline header: the client's method type
//! makes them optional, and a query key leaves them out, since they change on every call. One
//! helper, so the client and the queries never disagree on the list.

use seampact_ir::{Idempotency, Operation};

/// The idempotency header pair of a derived policy.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FilledIdempotency {
    /// The request header the client fills with a fresh key.
    pub header: String,
    /// The response header that marks a replayed answer.
    pub replay_header: String,
}

/// The headers the client fills for one operation, and whether its method needs a timeout from
/// the caller.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientFilledHeaders {
    /// The derived idempotency policy's headers, when the operation has one.
    pub idempotency: Option<FilledIdempotency>,
    /// The filled headers as lower-case request keys, as the client keys request headers.
    pub filled_header_keys: Vec<String>,
    /// A deadline header with no budget: the caller passes the timeout the header carries.
    pub needs_timeout: bool,
}

/// The headers the client fills for `operation`.
#[must_use]
pub fn client_filled_headers_of(operation: &Operation) -> ClientFilledHeaders {
    let derived = match &operation.idempotency {
        Some(Idempotency::Derived(policy)) => Some(FilledIdempotency {
            header: policy.header.clone(),
            replay_header: policy.replay_header.clone(),
        }),
        _ => None,
    };
    let filled_headers = derived
        .iter()
        .map(|policy| policy.header.as_str())
        .chain(operation.deadline_header.as_deref());

    ClientFilledHeaders {
        filled_header_keys: filled_headers.map(str::to_lowercase).collect(),
        needs_timeout: operation.deadline_header.is_some() && operation.budget_ms.is_none(),
        idempotency: derived,
    }
}

#[cfg(test)]
mod tests {
    use seampact_ir::ContractIr;

    use super::*;

    fn operation_with_derived_idempotency() -> Operation {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/expected/reference/ir/tasks.json"
        ))
        .unwrap();
        let ir = ContractIr::from_json_text(&text).unwrap();

        ir.operations
            .into_iter()
            .find(|operation| matches!(operation.idempotency, Some(Idempotency::Derived(_))))
            .unwrap()
    }

    #[test]
    fn lowers_each_filled_header_with_the_full_unicode_mapping() {
        let mut operation = operation_with_derived_idempotency();

        if let Some(Idempotency::Derived(policy)) = &mut operation.idempotency {
            policy.header = "Idempotency-Clé".to_owned();
        }

        operation.deadline_header = Some("X-ΔΕΑΔΛΙΝΣ".to_owned());
        operation.budget_ms = None;

        let filled = client_filled_headers_of(&operation);

        assert_eq!(filled.filled_header_keys, ["idempotency-clé", "x-δεαδλινς"]);
        assert_eq!(
            filled.idempotency.map(|policy| policy.header),
            Some("Idempotency-Clé".to_owned())
        );
        assert!(filled.needs_timeout);
    }

    #[test]
    fn a_deadline_with_a_budget_needs_no_timeout_from_the_caller() {
        let mut operation = operation_with_derived_idempotency();

        operation.idempotency = None;
        operation.deadline_header = Some("X-Deadline".to_owned());
        operation.budget_ms = Some(500);

        let filled = client_filled_headers_of(&operation);

        assert_eq!(filled.idempotency, None);
        assert_eq!(filled.filled_header_keys, ["x-deadline"]);
        assert!(!filled.needs_timeout);
    }
}
