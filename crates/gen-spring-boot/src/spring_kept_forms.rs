//! The kept forms of the shared plan, completed as the Spring target reads them (`KeptForms.kt`).
//!
//! The shared plan sorts the errors by code and leaves the principal schema of each identity to
//! the PHP identity module; the Spring target keeps the errors in the order the operations first
//! declare them (the order of the sealed `permits`) and generates a record for each principal.

use seampact_code_model::{identity_of, principal_schema};
use seampact_ir::{ContractIr, ErrorCode};
use seampact_plan::server_forms::KeptForms;

/// `kept` with its errors in declaration order and the principal schemas among its objects.
#[must_use]
pub fn spring_kept_forms(ir: &ContractIr, mut kept: KeptForms) -> KeptForms {
    let mut errors: Vec<ErrorCode> = Vec::new();

    for operation in kept
        .operations
        .iter()
        .filter_map(|kept_operation| ir.operations.get(kept_operation.index))
    {
        for error in &operation.errors {
            if kept.errors.contains(&error.code) && !errors.contains(&error.code) {
                errors.push(error.code.clone());
            }
        }
    }

    // An error no operation declares stays, after the declared ones, in the plan's order.
    errors.extend(
        kept.errors
            .iter()
            .filter(|code| !errors.contains(code))
            .cloned()
            .collect::<Vec<_>>(),
    );
    kept.errors = errors;

    for kept_operation in &kept.operations.clone() {
        let principal = ir
            .operations
            .get(kept_operation.index)
            .and_then(identity_of)
            .and_then(|identity| principal_schema(ir, identity))
            .cloned();

        if let Some(schema) = principal.filter(|schema| !kept.objects.contains(schema)) {
            kept.objects.push(schema);
        }
    }

    kept
}
