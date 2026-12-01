//! The response shapes the node-server runtime answers through the api's format.

use seampact_ir::ResponseShape;
use seampact_plan::refuse_response_shape;
use seampact_target::{IrLocation, Refusal};

const SERVED_SHAPES: [&str; 5] = ["item", "table", "list", "page", "empty"];

/// The shape of the response at `location` as the route table holds it, or `None` with its
/// refusal pushed.
pub fn served_response_shape<'shape>(
    shape: &'shape ResponseShape,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Option<&'shape ResponseShape> {
    if SERVED_SHAPES.contains(&shape.as_str()) {
        return Some(shape);
    }

    refusals.push(refuse_response_shape(
        shape.as_str(),
        &location.below(&["shape"]),
    ));

    None
}
