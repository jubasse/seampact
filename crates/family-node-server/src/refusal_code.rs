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

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[
    RUNTIME_MISSING,
    RUNTIME_VERSION_MISMATCH,
    LINK_TYPES_SCHEMA_MISSING,
    LINK_VALIDATORS_PRINCIPAL_MISSING,
    SCHEME_UNRESOLVED,
    IR_CONCURRENCY_VERSION_NAME,
];
