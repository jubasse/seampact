//! The input validator of each operation.

use seampact_ir::OperationId;

use crate::validators::{FieldPlan, ObjectPlan, TypePlan};

/// One validator per operation for the whole request, `{ path, query, headers, body }` after
/// query decoding, each member present when the operation declares it: the one Standard Schema
/// call of ADR 0012 "The check order" step 6. Path and query keys are wire names, header keys
/// the lowercased wire names Node delivers. The query is always present, even without a declared
/// param, so that an unknown query key is refused on every operation; path and headers strip
/// unknown keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationInputPlan {
    /// The operation.
    pub operation_id: OperationId,
    /// Its input validator export in the layout.
    pub export_name: String,
    /// The path parameters, when the operation declares one.
    pub path: Option<ObjectPlan>,
    /// The query parameters.
    pub query: ObjectPlan,
    /// The headers, when the operation declares one.
    pub headers: Option<ObjectPlan>,
    /// The body, when the operation declares one.
    pub body: Option<BodyPlan>,
}

/// The JSON body: the input schema's validator, extended with the body fields of rule proofs
/// (ADR 0004 section 7), which keep the schema's strictness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyPlan {
    /// The body's plan.
    pub r#type: TypePlan,
    /// The proof fields added beside the schema's members.
    pub proof_fields: Vec<FieldPlan>,
}
