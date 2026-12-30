//! The schemas and the enums whose values the boundary checks.

use std::collections::HashSet;

use seampact_ir::{ContractIr, Direction, KnownSchemaRef, Requirement, SchemaId, TypeUse};

use crate::contract_facts::{access_identity, principal_schema};

/// The types of the requests, and two more the generated readers convert: the principals, which the app's hook answers,
/// and the parameters the contract gives a right or a rule.
#[derive(Debug, Clone)]
pub struct CheckedTypes<'run> {
    schemas: HashSet<&'run str>,
    enums: HashSet<&'run str>,
}

impl<'run> CheckedTypes<'run> {
    /// The types of `ir` the boundary checks.
    #[must_use]
    pub fn new(ir: &'run ContractIr) -> Self {
        let mut checked = Self {
            schemas: HashSet::new(),
            enums: HashSet::new(),
        };

        // First: the walk stops at a schema already added.
        checked.add_read_beside_requests(ir);

        for (schema_id, schema) in &ir.schemas {
            let directions = match KnownSchemaRef::try_from(schema) {
                Ok(KnownSchemaRef::Object(object)) => &object.directions,
                Ok(KnownSchemaRef::Map(map)) => &map.directions,
                Ok(KnownSchemaRef::Union(union)) => &union.directions,
                // The module of the types refuses it.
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

    /// Whether the boundary checks the values of the schema `schema_id`.
    #[must_use]
    pub fn has_schema(&self, schema_id: &SchemaId) -> bool {
        self.schemas.contains(schema_id.as_str())
    }

    /// Whether the boundary checks the values of the enum `enum_id`.
    #[must_use]
    pub fn has_enum(&self, enum_id: &str) -> bool {
        self.enums.contains(enum_id)
    }

    /// Adds what the principals and the parameters of requirements the operations ask hold, themselves included.
    fn add_read_beside_requests(&mut self, ir: &'run ContractIr) {
        // The module of the hooks refuses a principal of several variants, which has no schema here.
        let principals = ir
            .operations
            .iter()
            .filter_map(access_identity)
            .filter_map(|access| principal_schema(ir, access.identity))
            .map(SchemaId::as_str);
        let params = ir
            .operations
            .iter()
            .flat_map(|operation| &operation.requires)
            .filter_map(|requirement| params_schema(ir, requirement));
        let member_params = ir
            .operations
            .iter()
            .flat_map(|operation| &operation.field_rights)
            .filter(|field_right| {
                field_right.direction == Direction::Input && field_right.params.is_some()
            })
            .filter_map(|field_right| ir.rights.get(field_right.right.as_str())?.params.as_ref())
            .map(SchemaId::as_str);
        let mut pending: Vec<&str> = principals.chain(params).chain(member_params).collect();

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
                // The module of the types refuses both.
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

/// The schema of the parameters `requirement` gives, if any.
fn params_schema<'run>(ir: &'run ContractIr, requirement: &Requirement) -> Option<&'run str> {
    let schema = match requirement {
        Requirement::Right(asked) => {
            asked.params.as_ref()?;
            ir.rights.get(asked.right.as_str())?.params.as_ref()
        }
        Requirement::Rule(asked) => {
            asked.params.as_ref()?;
            ir.rules.get(asked.rule.as_str())?.params.as_ref()
        }
        // `hooks_module` refuses it.
        Requirement::Unknown(_) => None,
    };

    schema.map(SchemaId::as_str)
}
