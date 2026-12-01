//! The response headers a server writes from a response's own IR headers (ADR 0004 section 7).
//!
//! The deprecation, sunset and successor link of a deprecated operation, and the `ETag` of an
//! item versioned by `If-Match` (grammar section 6). The other response headers are written from
//! the members that derive them: the idempotency replay, `cache.etag` and the paging headers.

use seampact_ir::{ContractIr, Operation, Response};
use seampact_target::{IrLocation, Refusal, TargetFailure};

use crate::not_ported::node_server_plan_not_ported;

/// One response header the boundary writes from the route table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResponseHeaderEntry {
    /// A fixed text: the `Deprecation` (RFC 9745) or `Sunset` (RFC 8594) date.
    Text {
        /// The header's name.
        name: String,
        /// Its value.
        value: String,
    },
    /// The `Link` to the successor of a deprecated operation.
    SuccessorLink {
        /// The header's name.
        name: String,
        /// The successor's path, prefixed with the mount.
        path: String,
        /// The link relation.
        rel: String,
    },
    /// The `ETag` of an item versioned by `If-Match`.
    EntityTag {
        /// The header's name.
        name: String,
        /// The item property the version is compared with.
        field: String,
    },
}

/// The headers of `response` the boundary writes from the route table, in the response's order;
/// a header another member of the table writes is left out.
///
/// A header the server cannot write is pushed on `refusals` at
/// `<location>/headers/<index>` and left out.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a deprecation date that passed the calendar-date check has
/// no year, month and day.
pub fn response_header_entries(
    _ir: &ContractIr,
    _operation: &Operation,
    _response: &Response,
    _location: &IrLocation,
    _mount: &str,
    _refusals: &mut Vec<Refusal>,
) -> Result<Vec<ResponseHeaderEntry>, TargetFailure> {
    Err(node_server_plan_not_ported("responseHeaderEntries"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{assert_not_ported, reference_ir};

    #[test]
    fn the_response_header_entries_are_an_internal_failure_until_ported() {
        let ir = reference_ir();
        let Some(operation) = ir.operations.first() else {
            panic!("the reference IR has no operation");
        };
        let Some(response) = operation.responses.first() else {
            panic!("the first operation has no response");
        };
        let mut refusals = Vec::new();

        let failure = response_header_entries(
            &ir,
            operation,
            response,
            &IrLocation::root(),
            "",
            &mut refusals,
        )
        .unwrap_err();

        assert_not_ported(&failure, "responseHeaderEntries");
        assert_eq!(refusals, []);
    }
}
