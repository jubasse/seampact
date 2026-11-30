//! The validator of one object schema in one direction.

use indexmap::IndexMap;
use seampact_ir::SchemaId;

use crate::validators::ObjectPlan;

/// The validator of one object schema in one direction. An input refuses unknown keys and
/// reports every issue (ADR 0003 section 4), an output strips them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaPlan {
    /// The schema.
    pub schema_id: SchemaId,
    /// Its validator export in the layout.
    pub export_name: String,
    /// Its object validator.
    pub object: ObjectPlan,
}

/// The schemas of one direction by id, for a renderer that writes a reference inline.
pub type SchemasById<'plan> = IndexMap<&'plan SchemaId, &'plan SchemaPlan>;
