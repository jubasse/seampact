//! The literal refusal codes the plan functions answer, one `const` each, and their list.
//!
//! The plan's form-derived codes (`<form>.unsupported`) are `NotGeneratedForm`'s.

/// An operation error whose code is not in the errors registry.
pub const ERROR_CODE_UNDECLARED: &str = "error.code.undeclared";

/// Two headers of one operation whose names differ only by case.
pub const HEADER_NAME_DUPLICATE: &str = "header.name.duplicate";

/// A response with a shape that needs a body and has none.
pub const RESPONSE_BODY_MISSING: &str = "response.body.missing";

/// A page response whose operation has no paging style.
pub const RESPONSE_PAGE_STYLE_MISSING: &str = "response.page.style.missing";

/// A reference to a schema the IR does not declare.
pub const SCHEMA_REF_UNRESOLVED: &str = "schema.ref.unresolved";

/// A reference to an enum the IR does not declare.
pub const ENUM_REF_UNRESOLVED: &str = "enum.ref.unresolved";

/// Every literal code of the plan, in declaration order: the list each family's metadata names
/// among its `shared` lists.
pub const ALL: &[&str] = &[
    ERROR_CODE_UNDECLARED,
    HEADER_NAME_DUPLICATE,
    RESPONSE_BODY_MISSING,
    RESPONSE_PAGE_STYLE_MISSING,
    SCHEMA_REF_UNRESOLVED,
    ENUM_REF_UNRESOLVED,
];
