//! The literal refusal codes of the fetch client library, one `const` each, and their list.
//!
//! The codes of a form not generated yet, an unknown value, and `options.unknown` and
//! `options.invalid` are `seampact_target`'s.

/// The `errorStyle` option is not one of the styles.
pub const OPTIONS_ERROR_STYLE_INVALID: &str = "options.errorStyle.invalid";

/// The types link has no types for an operation. The node server library lists the same code, so
/// the unified list holds it once, from there; it is not in [`ALL`].
pub const LINK_TYPES_OPERATION_MISSING: &str = "link.types.operation.missing";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[OPTIONS_ERROR_STYLE_INVALID];
