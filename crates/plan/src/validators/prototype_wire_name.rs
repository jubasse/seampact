//! The wire name `__proto__`, refused where a generated object literal would write it as a key.

use seampact_target::{IrLocation, Refusal};

use crate::refusal_code::WIRE_NAME_PROTO_UNSUPPORTED;

/// The wire name that, as a plain key of an object literal, sets the prototype instead of a
/// property, so the generated checks of that property would be lost.
const PROTOTYPE_WIRE_NAME: &str = "__proto__";

/// Pushes the refusal of `wire_name` at `location` when it is `__proto__`, for a target that
/// writes the name as a key of an object literal.
pub fn refuse_prototype_wire_name(
    wire_name: &str,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    if wire_name != PROTOTYPE_WIRE_NAME {
        return;
    }

    refusals.push(prototype_wire_name_refusal(location));
}

fn prototype_wire_name_refusal(location: &IrLocation) -> Refusal {
    Refusal::new(
        WIRE_NAME_PROTO_UNSUPPORTED,
        format!(
            "The wire name '{PROTOTYPE_WIRE_NAME}' would set the prototype of the object the checks are written in, so its own checks would be lost; it is not generated yet."
        ),
        format!("Rename the wire name '{PROTOTYPE_WIRE_NAME}' in the contract."),
    )
    .with_member(&location.member)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_prototype_name_is_refused_at_its_location() {
        let location = IrLocation::schema_location("Task");
        let mut refusals = Vec::new();

        refuse_prototype_wire_name("title", &location, &mut refusals);
        refuse_prototype_wire_name("__proto__", &location, &mut refusals);

        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].code, "wire.name.proto.unsupported");
        assert_eq!(refusals[0].member.as_deref(), Some("/schemas/Task"));
    }
}
