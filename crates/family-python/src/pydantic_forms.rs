//! The contract forms the Pydantic targets, `FastAPI` and Ninja, do not generate yet, each
//! refused by name: a body other than JSON, a binary or redirect response, native access, and a
//! sort key restricted by a right. The forms no Python target serves are refused by the kept
//! forms, and unions and other schema forms by the schema models.

use seampact_ir::{Access, ContractIr, InputMediaType, ResponseShape};
use seampact_plan::server_forms::{Delivery, Refusals, refuse_restricted_sort_keys};
use seampact_target::IrLocation;

/// Refuses each form of the operations that the Pydantic targets do not serve.
pub fn refuse_unserved_forms(ir: &ContractIr, refusals: &mut Refusals) {
    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());

        if let Some(input) = &operation.input
            && input.media != InputMediaType::ApplicationJson
        {
            refusals.waiting(
                "input.media",
                &format!("A '{}' request body", input.media.as_str()),
                &at.below(&["input", "media"]),
                Delivery::Consumer,
            );
        }

        for (position, response) in operation.responses.iter().enumerate() {
            let shape_at = at.below_index("responses", position).below(&["shape"]);

            match &response.shape {
                ResponseShape::Binary | ResponseShape::Redirect => refusals.waiting(
                    &format!("response.{}", response.shape.as_str()),
                    &format!("A '{}' response", response.shape.as_str()),
                    &shape_at,
                    Delivery::Consumer,
                ),
                ResponseShape::Unknown(unknown) => {
                    refusals.unknown_value(&shape_at, unknown.as_str());
                }
                ResponseShape::Item
                | ResponseShape::Table
                | ResponseShape::List
                | ResponseShape::Page
                | ResponseShape::Empty => {}
            }
        }

        if let Access::Unknown(unknown) = &operation.access {
            refusals.waiting(
                &format!("access.{}", unknown.tag()),
                &format!("The access kind '{}'", unknown.tag()),
                &at.below(&["access"]),
                Delivery::Consumer,
            );
        }

        refuse_restricted_sort_keys(operation, &at, refusals);
    }
}
