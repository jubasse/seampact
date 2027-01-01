//! The map schemas, which only some targets write: the others refuse them by name.

use std::collections::HashSet;

use seampact_ir::{ContractIr, MapSchema, Schema, SchemaId, TypeUse};
use seampact_target::{IrLocation, TargetId};

use crate::server_forms::Delivery;
use crate::server_forms::reader::KeptFormsReader;

/// The targets that write a map schema as an inline PHP `array`.
const MAP_TARGETS: [&str; 1] = ["laravel"];

impl KeptFormsReader<'_> {
    // A map schema the target writes, as the type of an object property only: its values are read like any type, its keys are refused
    // (a PHP array keys by string).
    pub(super) fn read_map(&mut self, schema_id: &SchemaId, map: &MapSchema, at: &IrLocation) {
        if !generates_maps(self.target) {
            self.refusals
                .waiting("schema.map", "A map", at, Delivery::AfterOneZero);

            return;
        }

        if !self.in_object_property {
            self.refusals.waiting(
                "schema.map",
                "A map outside an object property",
                at,
                Delivery::AfterOneZero,
            );

            return;
        }

        // Its type would be written for ever. Left out of the kept maps, no writer expands it.
        if holds_itself(self.ir, schema_id) {
            self.refusals.waiting(
                "schema.recursive",
                &format!("The map '{schema_id}', which holds itself"),
                at,
                Delivery::AfterOneZero,
            );

            return;
        }

        if !self.maps.insert(schema_id.clone()) {
            return;
        }

        if map.keys.is_some() {
            self.refusals.waiting(
                "schema.map.keys",
                "A map with typed keys",
                &at.below(&["keys"]),
                Delivery::AfterOneZero,
            );
        }

        self.read_type(&map.values, &at.below(&["values"]));
    }
}

// Whether a value of the map is that map again, through lists and maps only: an object is a class
// of its own, which ends the type.
fn holds_itself(ir: &ContractIr, map_id: &SchemaId) -> bool {
    let mut pending = vec![map_id.as_str()];
    let mut walked = HashSet::new();

    while let Some(walked_id) = pending.pop() {
        let Some(Schema::Map(map)) = ir.schemas.get(walked_id) else {
            continue;
        };
        let mut value = &map.values;

        while let TypeUse::Array(array) = value {
            value = &array.items;
        }

        if let TypeUse::Ref(reference) = value {
            let held = reference.schema.as_str();

            if held == map_id.as_str() {
                return true;
            }

            if walked.insert(held) {
                pending.push(held);
            }
        }
    }

    false
}

fn generates_maps(target: TargetId) -> bool {
    MAP_TARGETS.contains(&target.as_str())
}
