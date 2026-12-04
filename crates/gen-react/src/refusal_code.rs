//! The literal refusal codes of the react target, one `const` each, and their list.
//!
//! The codes the query options and the `itemsOf` artefact answer are the front queries
//! library's; `names.collision` is the plan's.

/// The `useClientDirective` option is not `on` or `off`.
pub const OPTIONS_USE_CLIENT_DIRECTIVE_INVALID: &str = "options.useClientDirective.invalid";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[OPTIONS_USE_CLIENT_DIRECTIVE_INVALID];
