//! The members of a reply only some callers may see: where an operation answers them.

use seampact_ir::{Direction, FieldRight, Operation, Response, SchemaId, TypeUse};
use seampact_target::IrLocation;

use super::OperationsModule;

/// An output right names a schema that is the body of no response.
const FIELD_RIGHT_RESPONSE_MISSING: &str = "fieldRight.response.missing";

/// The rights `operation` asks on the members of its replies, each with its place among the field rights.
pub(crate) fn output_rights(operation: &Operation) -> impl Iterator<Item = (usize, &FieldRight)> {
    operation
        .field_rights
        .iter()
        .enumerate()
        .filter(|(_, field_right)| field_right.direction == Direction::Output)
}

/// The rights `operation` asks on the members of the body of `response`.
pub(super) fn rights_of_response<'run>(
    operation: &'run Operation,
    response: &Response,
) -> impl Iterator<Item = &'run FieldRight> {
    let root = root_schema(response);

    output_rights(operation)
        .map(|(_, field_right)| field_right)
        .filter(move |field_right| root == Some(&field_right.schema))
}

/// The schema the field pointers of `response` start at: that of its body, or of each item of a list.
fn root_schema(response: &Response) -> Option<&SchemaId> {
    let mut body = response.body.as_ref()?;

    while let TypeUse::Array(list) = body {
        body = &list.items;
    }

    match body {
        TypeUse::Ref(root) => Some(&root.schema),
        _ => None,
    }
}

impl OperationsModule<'_, '_> {
    /// Refuses each output right of `operation` that no response holds: nothing would ask it.
    pub(super) fn refuse_unheld_rights(&mut self, operation: &Operation, at: &IrLocation) {
        for (index, field_right) in output_rights(operation) {
            let is_held = operation
                .responses
                .iter()
                .any(|response| root_schema(response) == Some(&field_right.schema));

            if !is_held {
                self.refusals.inconsistent(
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
}
