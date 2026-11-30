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

/// A schema reference in a direction the schema's `directions` do not list.
pub const SCHEMA_DIRECTION_MISSING: &str = "schema.direction.missing";

/// A `minLength` or `maxLength` on a scalar that is not a string.
pub const SCALAR_LENGTH_MISPLACED: &str = "scalar.length.misplaced";

/// A `pattern` on a scalar that is not a string.
pub const SCALAR_PATTERN_MISPLACED: &str = "scalar.pattern.misplaced";

/// A numeric bound on a scalar that is neither an integer nor a number.
pub const SCALAR_BOUND_MISPLACED: &str = "scalar.bound.misplaced";

/// A `multipleOf` step on a scalar that is not an integer.
pub const SCALAR_MULTIPLE_OF_MISPLACED: &str = "scalar.multipleOf.misplaced";

/// A `multipleOf` step that is not a decimal above zero.
pub const SCALAR_MULTIPLE_OF_NOT_POSITIVE: &str = "scalar.multipleOf.notPositive";

/// Every literal code of the plan, in declaration order: the list each family's metadata names
/// among its `shared` lists.
pub const ALL: &[&str] = &[
    ERROR_CODE_UNDECLARED,
    HEADER_NAME_DUPLICATE,
    RESPONSE_BODY_MISSING,
    RESPONSE_PAGE_STYLE_MISSING,
    SCHEMA_REF_UNRESOLVED,
    ENUM_REF_UNRESOLVED,
    SCHEMA_DIRECTION_MISSING,
    SCALAR_LENGTH_MISPLACED,
    SCALAR_PATTERN_MISPLACED,
    SCALAR_BOUND_MISPLACED,
    SCALAR_MULTIPLE_OF_MISPLACED,
    SCALAR_MULTIPLE_OF_NOT_POSITIVE,
];
