//! The literal refusal codes of the Rust server library, one `const` each, and their list.
//!
//! The codes of a form not generated yet are `seampact_target`'s and `seampact_plan`'s.

/// `frameworkEtag` is set, but no Rust framework adds an `ETag`.
pub const OPTIONS_FRAMEWORK_ETAG_UNSUPPORTED: &str = "options.frameworkEtag.unsupported";

/// Every code of this module, in declaration order: the list each Rust target's metadata names
/// among its `shared` lists.
pub const ALL: &[&str] = &[OPTIONS_FRAMEWORK_ETAG_UNSUPPORTED];
