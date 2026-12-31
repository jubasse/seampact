//! The forms a native server target generates, read from the operations the entry keeps
//! (`KeptForms.php`, `ResponseHeaderEntries.php`).

use indexmap::IndexMap;
use seampact_ir::{ContractIr, EnumId, ErrorCode, Operation, OperationId, Param, SchemaId};
use seampact_target::{TargetFailure, TargetId};

use crate::Collected;
use crate::server_forms::FormRelease;
use crate::server_forms::reader::KeptFormsReader;

/// The format of a string that holds a UUID.
pub const FORMAT_UUID: &str = "uuid";

/// The format of a string that holds a date and time.
pub const FORMAT_DATE_TIME: &str = "date-time";

/// The derivations of the header params the boundary consumes itself: the credentials and the
/// CSRF token never reach the handler. A name ending with `.` is a prefix.
const BOUNDARY_HEADER_DERIVATIONS: [&str; 2] = ["identity.authenticate", "csrf."];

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
    SuccessorLink {
        /// The successor's path, as the contract writes it.
        path: String,
        /// The link relation.
        rel: String,
    },
    /// The entity tag of a concurrency version.
    EntityTag {
        /// The item property the version is compared with.
        field: String,
    },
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
    /// The map schemas they reach, for a target that writes them, sorted the same way.
    pub maps: Vec<SchemaId>,
    /// The union schemas they reach, for a target that generates them, sorted the same way.
    pub unions: Vec<SchemaId>,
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

/// What a target reads of the schemas its operations and its identities reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemaReading {
    /// What it reads of an identity's principal.
    pub principals: PrincipalReading,
    /// The string formats it types beyond `uuid` and `date-time`, wherever a value is read or
    /// written; every other target refuses them.
    pub typed_string_formats: &'static [&'static str],
}

/// What a target reads of the principal an identity's authenticate hook returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrincipalReading {
    /// The enums of its members; the target checks the members itself.
    Enums,
    /// The enums of its members, and a member's default, which is refused; the target checks the
    /// member types itself.
    EnumsAndDefaults,
    /// Its whole schema, kept and refused as the schema of a body.
    Schema {
        /// The formats a body refuses and a principal keeps: the target has a type that holds
        /// their values, and the app, not the wire, builds them. Beside those of
        /// [`SchemaReading::typed_string_formats`].
        typed_formats: &'static [&'static str],
    },
}

/// The kept forms of `ir`, with the refusals of the forms the target does not generate; of a
/// principal, the enums only.
///
/// The IR holds the operations the entry keeps. A form no kept operation carries is neither
/// generated nor refused; the schemas, enums and errors the kept operations reach are collected.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when an IR template does not encode, or a deprecation date that
/// passed the calendar-date check has no year, month and day.
pub fn plan_kept_forms(
    ir: &ContractIr,
    request: &KeptFormsRequest<'_>,
) -> Result<Collected<KeptForms>, TargetFailure> {
    let reading = SchemaReading {
        principals: PrincipalReading::Enums,
        typed_string_formats: &[],
    };

    plan_kept_forms_with_reading(ir, request, reading)
}

/// [`plan_kept_forms`], with what the target reads of the schemas.
///
/// # Errors
///
/// Those of [`plan_kept_forms`].
pub fn plan_kept_forms_with_reading(
    ir: &ContractIr,
    request: &KeptFormsRequest<'_>,
    reading: SchemaReading,
) -> Result<Collected<KeptForms>, TargetFailure> {
    KeptFormsReader::new(ir, request, reading).read()
}

/// The header params of `operation` that reach the handler.
#[must_use]
pub fn handler_headers(operation: &Operation) -> Vec<&Param> {
    operation
        .params
        .header
        .iter()
        .filter(|param| {
            let derivation = param
                .derived_from
                .as_ref()
                .map_or("", |derived| derived.derivation.as_str());

            !BOUNDARY_HEADER_DERIVATIONS
                .iter()
                .any(|consumed| is_consumed_by(consumed, derivation))
        })
        .collect()
}

fn is_consumed_by(consumed: &str, derivation: &str) -> bool {
    derivation == consumed || (consumed.ends_with('.') && derivation.starts_with(consumed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boundary_derivations_name_one_header_or_a_prefix() {
        assert!(is_consumed_by(
            "identity.authenticate",
            "identity.authenticate"
        ));
        assert!(!is_consumed_by(
            "identity.authenticate",
            "identity.authenticate.x"
        ));
        assert!(is_consumed_by("csrf.", "csrf.cookieWrite"));
        assert!(!is_consumed_by("csrf.", "csrf"));
        assert!(!is_consumed_by("csrf.", ""));
    }
}
