//! The literal refusal codes of the Node server library, one `const` each, and their list.
//!
//! The codes of a form not generated yet and of an unknown value are `seampact_target`'s.

/// The runtime package is not installed for the entry.
pub const RUNTIME_MISSING: &str = "runtime.missing";

/// The installed runtime is not one the generator writes for.
pub const RUNTIME_VERSION_MISMATCH: &str = "runtime.version-mismatch";

/// The types link has no output type for an identity's principal schema.
pub const LINK_TYPES_SCHEMA_MISSING: &str = "link.types.schema.missing";

/// The validators link has no output validator for an identity's principal schema.
pub const LINK_VALIDATORS_PRINCIPAL_MISSING: &str = "link.validators.principal.missing";

/// An operation's scheme is not declared or not known.
pub const SCHEME_UNRESOLVED: &str = "scheme.unresolved";

/// A header version without its header name.
pub const IR_CONCURRENCY_VERSION_NAME: &str = "ir.concurrency.version.name";

/// An operation declares an error code the IR does not declare.
pub const ERROR_UNRESOLVED: &str = "error.unresolved";

/// An operation's access names an identity the IR does not declare.
pub const IDENTITY_UNRESOLVED: &str = "identity.unresolved";

/// A signature scheme names no header.
pub const SCHEME_SIGNATURE_HEADER: &str = "scheme.signature.header";

/// The validators link has no input validator for an operation.
pub const LINK_VALIDATORS_OPERATION_MISSING: &str = "link.validators.operation.missing";

/// The types link has no types for an operation.
pub const LINK_TYPES_OPERATION_MISSING: &str = "link.types.operation.missing";

/// A table response whose operation's resource has no item id property.
pub const OPERATION_TABLE_ID_PROPERTY_MISSING: &str = "operation.table.idProperty.missing";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[
    RUNTIME_MISSING,
    RUNTIME_VERSION_MISMATCH,
    LINK_TYPES_SCHEMA_MISSING,
    LINK_VALIDATORS_PRINCIPAL_MISSING,
    SCHEME_UNRESOLVED,
    IR_CONCURRENCY_VERSION_NAME,
    ERROR_UNRESOLVED,
    IDENTITY_UNRESOLVED,
    SCHEME_SIGNATURE_HEADER,
    LINK_VALIDATORS_OPERATION_MISSING,
    LINK_TYPES_OPERATION_MISSING,
    OPERATION_TABLE_ID_PROPERTY_MISSING,
];
