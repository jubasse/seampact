//! The literal refusal codes of the validators library, one `const` each, and their list.
//!
//! `options.unknown` and `options.invalid` are `seampact_target`'s.

/// A `rules` option that is not one of the rule modes.
pub const OPTIONS_RULES_INVALID: &str = "options.rules.invalid";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[OPTIONS_RULES_INVALID];
