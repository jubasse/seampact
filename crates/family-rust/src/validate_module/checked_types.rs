//! The schemas and the enums whose values the boundary checks.

use std::collections::HashSet;

use seampact_code_model::{access_identity, principal_schema};
use seampact_ir::{ContractIr, Direction, KnownSchemaRef, SchemaId, TypeUse};

/// The types of the requests, and those the principal of a caller holds: the app's hook answers it, so the boundary
/// checks it as it checks an input.
pub(super) struct CheckedTypes<'run> {
    schemas: HashSet<&'run str>,
    enums: HashSet<&'run str>,
}

impl<'run> CheckedTypes<'run> {
    pub(super) fn new(ir: &'run ContractIr) -> Self {
        let mut checked = Self {
            schemas: HashSet::new(),
            enums: HashSet::new(),
        };

        // First: the walk stops at a schema already added.
        checked.add_principals(ir);

        for (schema_id, schema) in &ir.schemas {
            let directions = match KnownSchemaRef::try_from(schema) {
                Ok(KnownSchemaRef::Object(object)) => &object.directions,
                Ok(KnownSchemaRef::Map(map)) => &map.directions,
                Ok(KnownSchemaRef::Union(union)) => &union.directions,
                // `schemas_module` refuses it.
                Err(_) => continue,
            };

            if directions.contains(&Direction::Input) {
                checked.schemas.insert(schema_id.as_str());
            }
        }

        for (enum_id, enumeration) in &ir.enums {
            if enumeration.directions.contains(&Direction::Input) {
                checked.enums.insert(enum_id.as_str());
            }
        }

        checked
    }

    pub(super) fn has_schema(&self, schema_id: &SchemaId) -> bool {
        self.schemas.contains(schema_id.as_str())
    }

    pub(super) fn has_enum(&self, enum_id: &str) -> bool {
        self.enums.contains(enum_id)
    }

    /// Adds what the principal of each identity an operation asks holds, itself included.
    fn add_principals(&mut self, ir: &'run ContractIr) {
        // `hooks_module` refuses a principal of several variants, which has no schema here.
        let mut pending: Vec<&str> = ir
            .operations
            .iter()
            .filter_map(access_identity)
            .filter_map(|access| principal_schema(ir, access.identity))
            .map(SchemaId::as_str)
            .collect();

        while let Some(schema_id) = pending.pop() {
            if !self.schemas.insert(schema_id) {
                continue;
            }

            match ir.schemas.get(schema_id).map(KnownSchemaRef::try_from) {
                Some(Ok(KnownSchemaRef::Object(object))) => {
                    for property in &object.properties {
                        pending.extend(self.add_enum_or_schema(&property.r#type));
                    }
                }
                Some(Ok(KnownSchemaRef::Map(map))) => {
                    pending.extend(self.add_enum_or_schema(&map.values));
                }
                Some(Ok(KnownSchemaRef::Union(union))) => {
                    pending.extend(union.variants.iter().map(|variant| variant.schema.as_str()));
                }
                // `schemas_module` refuses both.
                Some(Err(_)) | None => {}
            }
        }
    }

    /// Adds the enum a value or its items have, or gives the schema they have.
    fn add_enum_or_schema(&mut self, type_use: &'run TypeUse) -> Option<&'run str> {
        match type_use {
            TypeUse::Array(array) => self.add_enum_or_schema(&array.items),
            TypeUse::Ref(reference) => Some(reference.schema.as_str()),
            TypeUse::Enum(enumeration) => {
                self.enums.insert(enumeration.r#enum.as_str());

                None
            }
            // No other type names a declaration this library writes: a JSON string content is refused.
            _ => None,
        }
    }
}
