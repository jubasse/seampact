//! The literal refusal codes of the Spring Boot target that no other target answers.
//!
//! The codes the PHP library lists too (`options.indent.invalid`, `options.layout.unsupported`,
//! `options.handlers.unsupported`, `options.naming.unsupported`) are written by this target
//! beside them and are not listed twice.

/// The `package` option is missing.
pub const OPTIONS_PACKAGE_MISSING: &str = "options.package.missing";

/// The `package` option is not a Java package name.
pub const OPTIONS_PACKAGE_INVALID: &str = "options.package.invalid";

/// The `springSecurity` option is neither a flag nor `{ matchers: flag }`.
pub const OPTIONS_SPRING_SECURITY_INVALID: &str = "options.springSecurity.invalid";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[
    OPTIONS_PACKAGE_MISSING,
    OPTIONS_PACKAGE_INVALID,
    OPTIONS_SPRING_SECURITY_INVALID,
];
