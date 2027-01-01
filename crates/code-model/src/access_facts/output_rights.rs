//! The rights an operation asks on the members of its replies, and the response that holds each.

use seampact_ir::{Direction, FieldRight, Operation, Response, SchemaId, TypeUse};
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

/// An output right names a schema that is the body of no response.
const FIELD_RIGHT_RESPONSE_MISSING: &str = "fieldRight.response.missing";

/// The rights `operation` asks on the members of its replies, each with its place among the field
/// rights.
pub fn output_rights(operation: &Operation) -> impl Iterator<Item = (usize, &FieldRight)> {
    operation
        .field_rights
        .iter()
        .enumerate()
        .filter(|(_, field_right)| field_right.direction == Direction::Output)
}

/// The rights `operation` asks on the members of the body of `response`.
pub fn rights_of_response<'run>(
    operation: &'run Operation,
    response: &Response,
) -> impl Iterator<Item = &'run FieldRight> {
    let root = root_schema(response);

    output_rights(operation)
        .map(|(_, field_right)| field_right)
        .filter(move |field_right| root == Some(&field_right.schema))
}

/// The schema the field pointers of `response` start at: that of its body, or of each item of a
/// list.
#[must_use]
pub fn root_schema(response: &Response) -> Option<&SchemaId> {
    let mut body = response.body.as_ref()?;

    while let TypeUse::Array(list) = body {
        body = &list.items;
    }

    match body {
        TypeUse::Ref(root) => Some(&root.schema),
        _ => None,
    }
}

/// Refuses each output right of the `operation` at `at` that no response holds: nothing would ask
/// it.
pub fn refuse_unheld_rights(operation: &Operation, at: &IrLocation, refusals: &mut Refusals) {
    for (index, field_right) in output_rights(operation) {
        let is_held = operation
            .responses
            .iter()
            .any(|response| root_schema(response) == Some(&field_right.schema));

        if !is_held {
            refusals.inconsistent(
                FIELD_RIGHT_RESPONSE_MISSING,
                &format!(
                    "No response of the operation has a body of the schema '{}', whose member asks a right",
                    field_right.schema.as_str()
                ),
                &at.below_index("fieldRights", index).below(&["schema"]),
            );
        }
    }
}
