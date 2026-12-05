//! The forms a native server target generates, read from the operations the entry keeps
//! (`KeptForms.php`, `ResponseHeaderEntries.php`).

use indexmap::IndexMap;
use seampact_ir::{ContractIr, EnumId, ErrorCode, OperationId, SchemaId};
use seampact_target::{TargetFailure, TargetId};

use crate::Collected;
use crate::not_ported::server_forms_not_ported;
use crate::server_forms::FormRelease;

/// One kept operation and its index in the IR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptOperation {
    /// Its index in the IR's operations.
    pub index: usize,
    /// Its id.
    pub operation_id: OperationId,
}

/// What a header a response writes from its own IR header carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResponseHeaderValue {
    /// A fixed text (a deprecation or sunset date already formatted).
    Text(String),
    /// The successor link of a deprecated operation.
    SuccessorLink,
    /// The entity tag of a concurrency version.
    EntityTag,
}

/// One header a response writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseHeaderEntry {
    /// The header's name.
    pub name: String,
    /// What it carries.
    pub value: ResponseHeaderValue,
}

/// The headers the response of one status writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusHeaders {
    /// The status.
    pub status: u16,
    /// The headers, in the IR's order.
    pub entries: Vec<ResponseHeaderEntry>,
}

/// The forms an entry keeps: its operations, and the schemas, enums and errors they reach.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeptForms {
    /// The kept operations, in the IR's order.
    pub operations: Vec<KeptOperation>,
    /// The object schemas the kept operations reach, sorted by id in byte order (1.x `ksort`).
    pub objects: Vec<SchemaId>,
    /// The enums they reach, sorted the same way.
    pub enums: Vec<EnumId>,
    /// The errors they reach, sorted the same way.
    pub errors: Vec<ErrorCode>,
    /// The headers each kept operation's responses write, by status, in the IR's order.
    pub response_headers: IndexMap<OperationId, Vec<StatusHeaders>>,
}

/// What a target asks of the kept-forms plan.
#[derive(Debug, Clone, Copy)]
pub struct KeptFormsRequest<'run> {
    /// The target, named by the refusals.
    pub target: TargetId,
    /// The arrival of each form the target brings later.
    pub releases: &'run [FormRelease],
}

/// The kept forms of `ir`, with the refusals of the forms the target does not generate.
///
/// # Errors
///
/// [`TargetFailure::Internal`] until the PHP planning brief ports the body.
pub fn plan_kept_forms(
    ir: &ContractIr,
    request: &KeptFormsRequest<'_>,
) -> Result<Collected<KeptForms>, TargetFailure> {
    let _ = (ir, request);

    Err(server_forms_not_ported("plan_kept_forms"))
}
