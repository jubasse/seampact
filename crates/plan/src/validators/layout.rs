//! The planned names a validators plan reads: every validator export, named by the family.

use indexmap::IndexMap;
use seampact_ir::{OperationId, SchemaId};

use crate::SchemaDirection;

/// Every export name a validators target writes, the same in every style, planned once by the
/// family so that `describe` and `generate` cannot disagree. The plan reads it and never names
/// a validator itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatorsLayout {
    /// The validator export of each schema, the same name in each direction module the schema
    /// has.
    pub schema_export_names: IndexMap<SchemaId, String>,
    /// The known directions of each schema, in [`SchemaDirection`] order.
    pub schema_directions: IndexMap<SchemaId, Vec<SchemaDirection>>,
    /// The input validator export of each operation.
    pub operation_export_names: IndexMap<OperationId, String>,
}
