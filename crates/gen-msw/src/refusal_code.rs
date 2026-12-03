//! The literal refusal codes of the msw target, one `const` each, and their list.
//!
//! The codes of a form not generated yet, an unknown option and an invalid one are
//! `seampact_target`'s; the plan's list holds the codes of the forms the client refuses.

/// The operation's mock member is the name of the list of every default handler.
pub const NAMES_COLLISION: &str = "names.collision";

/// The `validateRequests` option, a form that waits.
pub const OPTIONS_VALIDATE_REQUESTS_UNSUPPORTED: &str = "options.validateRequests.unsupported";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[NAMES_COLLISION, OPTIONS_VALIDATE_REQUESTS_UNSUPPORTED];
