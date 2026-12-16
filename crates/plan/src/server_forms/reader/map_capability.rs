//! The map schemas, which only some targets write: the others refuse them by name.

use seampact_ir::{MapSchema, SchemaId};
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

fn generates_maps(target: TargetId) -> bool {
    MAP_TARGETS.contains(&target.as_str())
}
