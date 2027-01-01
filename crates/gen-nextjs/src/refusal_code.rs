//! The literal refusal codes of the `nextjs` target, one `const` each, and their list.
//!
//! The codes derived from a form (`<form>.unsupported`) are `NotGeneratedForm`'s.

pub use seampact_plan::refusal_code::{
    BOOT_CHECK_FRAMEWORK_ROUTES_UNSUPPORTED, FRAMEWORK_ROUTES_UNSUPPORTED,
};

/// The api is served under an empty base path, so its catch-all route file would take every page.
pub const PATH_BASE_EMPTY_UNSUPPORTED: &str = "path.base.empty.unsupported";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[PATH_BASE_EMPTY_UNSUPPORTED];
