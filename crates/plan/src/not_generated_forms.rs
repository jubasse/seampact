//! The wire forms the fetch client and the Node servers both refuse by name, so one form gets one
//! code and message.

use seampact_ir::{Param, QueryWire, QueryWireKind};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet, refuse_unknown_value_at,
};

/// A file download and a redirect bypass the format (ADR 0004 section 8); no generated code
/// answers either yet.
const NOT_GENERATED_SHAPES: [&str; 2] = ["binary", "redirect"];

/// The only style of a query parameter a server reads.
const FORM_STYLE: &str = "form";

/// The refusal of a response shape the target does not serve: by name when known, else as an
/// unknown value.
#[must_use]
pub fn refuse_response_shape(shape: &str, shape_location: &IrLocation) -> Refusal {
    if NOT_GENERATED_SHAPES.contains(&shape) {
        refuse_not_generated_yet(
            NotGeneratedForm::ResponseShape,
            &format!("A '{shape}' response"),
            shape_location,
        )
    } else {
        refuse_unknown_value_at(shape_location, shape)
    }
}

/// The refusal of a query list sent as `name[]`, at the query param's wire.
#[must_use]
pub fn refuse_brackets_query_list(wire_location: &IrLocation) -> Refusal {
    refuse_not_generated_yet(
        NotGeneratedForm::QueryListBrackets,
        "A list sent as 'name[]'",
        &wire_location.below(&["brackets"]),
    )
}

/// The refusal of a query `param` sent in a `wire` form no server reads, found at `wire_location`.
#[must_use]
pub fn refuse_query_wire(
    param: &Param,
    wire: &QueryWire,
    wire_location: &IrLocation,
) -> Option<Refusal> {
    if wire.kind == QueryWireKind::List && wire.brackets {
        return Some(refuse_brackets_query_list(wire_location));
    }

    (wire.style.as_str() != FORM_STYLE).then(|| {
        refuse_not_generated_yet(
            NotGeneratedForm::QueryWire,
            &format!("The query wire form of '{}'", param.name),
            wire_location,
        )
    })
}
