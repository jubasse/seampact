//! The IR-consistency faults several families refuse, each with one code and one message.
//!
//! The compiler never writes these forms; a family meets them only in a hand-edited or
//! out-of-revision IR.

use std::collections::HashSet;

use seampact_ir::Param;
use seampact_target::{IrLocation, Refusal, refuse_inconsistent_ir};

use crate::refusal_code;

/// The refusal of a reference to a schema the IR does not declare, at the reference.
#[must_use]
pub fn refuse_undeclared_schema(schema_id: &str, location: &IrLocation) -> Refusal {
    refuse_inconsistent_ir(
        refusal_code::SCHEMA_REF_UNRESOLVED,
        &format!("The schema '{schema_id}' is not declared"),
        location,
    )
}

/// The refusal of a reference to an enum the IR does not declare, at the reference.
#[must_use]
pub fn refuse_undeclared_enum(enum_id: &str, location: &IrLocation) -> Refusal {
    refuse_inconsistent_ir(
        refusal_code::ENUM_REF_UNRESOLVED,
        &format!("The enum '{enum_id}' is not declared"),
        location,
    )
}

/// The refusal of an operation error whose code is not in the errors registry, at the code.
#[must_use]
pub fn refuse_undeclared_error_code(code: &str, location: &IrLocation) -> Refusal {
    refuse_inconsistent_ir(
        refusal_code::ERROR_CODE_UNDECLARED,
        &format!("The error code '{code}' is not in the errors registry"),
        location,
    )
}

/// The refusals of the headers whose names repeat an earlier one without regard to case, each at
/// its `name` below `location`, the headers list.
#[must_use]
pub fn refuse_duplicate_headers(headers: &[Param], location: &IrLocation) -> Vec<Refusal> {
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut refusals: Vec<Refusal> = Vec::new();

    for (index, header) in headers.iter().enumerate() {
        let lowercase_name = header.name.to_lowercase();

        if seen_names.contains(&lowercase_name) {
            refusals.push(refuse_inconsistent_ir(
                refusal_code::HEADER_NAME_DUPLICATE,
                &format!(
                    "The header '{}' is declared twice, compared without regard to case",
                    header.name
                ),
                &location.below(&[&index.to_string(), "name"]),
            ));
        }

        seen_names.insert(lowercase_name);
    }

    refusals
}

/// The refusal of a page response whose operation names no paging style the IR declares, at the
/// response.
#[must_use]
pub fn refuse_page_without_paging_style(location: &IrLocation) -> Refusal {
    refuse_inconsistent_ir(
        refusal_code::RESPONSE_PAGE_STYLE_MISSING,
        "A page response has no paging style",
        location,
    )
}

/// The refusal of a response whose `shape` needs a body and has none, at the response.
#[must_use]
pub fn refuse_response_without_body(shape: &str, location: &IrLocation) -> Refusal {
    refuse_inconsistent_ir(
        refusal_code::RESPONSE_BODY_MISSING,
        &format!("A '{shape}' response has no body"),
        location,
    )
}
