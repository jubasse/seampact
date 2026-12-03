//! The literal refusal codes of the fetch client library, one `const` each, and their list.
//!
//! The codes of a form not generated yet, an unknown value, and `options.unknown` and
//! `options.invalid` are `seampact_target`'s.

/// The `errorStyle` option is not one of the styles.
pub const OPTIONS_ERROR_STYLE_INVALID: &str = "options.errorStyle.invalid";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[OPTIONS_ERROR_STYLE_INVALID];
