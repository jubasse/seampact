//! The literal refusal codes of the PHP library, one `const` each, and their list.
//!
//! The codes of a form not generated yet and of an unknown value are `seampact_target`'s and
//! `seampact_plan`'s.

/// The `indent` option is not a number of spaces from 1 to 8.
pub const OPTIONS_INDENT_INVALID: &str = "options.indent.invalid";

/// The `rules` option is not one of the modes.
pub const OPTIONS_RULES_INVALID: &str = "options.rules.invalid";

/// The `responses` option is not one of the modes.
pub const OPTIONS_RESPONSES_INVALID: &str = "options.responses.invalid";

/// The `frameworkEtag` option is not one of the modes.
pub const OPTIONS_FRAMEWORK_ETAG_INVALID: &str = "options.frameworkEtag.invalid";

/// The `bodyValidation` option is not true or false.
pub const OPTIONS_BODY_VALIDATION_INVALID: &str = "options.bodyValidation.invalid";

/// The `catchAll` option is not true or false.
pub const OPTIONS_CATCH_ALL_INVALID: &str = "options.catchAll.invalid";

/// The `layout` option is set; a PHP target takes no other layout than one file per class.
pub const OPTIONS_LAYOUT_UNSUPPORTED: &str = "options.layout.unsupported";

/// The `handlers` option is something else than `perResource`.
pub const OPTIONS_HANDLERS_UNSUPPORTED: &str = "options.handlers.unsupported";

/// A naming option of ADR 0007 is set; a PHP target names with the defaults.
pub const OPTIONS_NAMING_UNSUPPORTED: &str = "options.naming.unsupported";

/// The `bootCheck` switch waits for the target's boundary release.
pub const ARTEFACTS_BOOT_CHECK_UNSUPPORTED: &str = "artefacts.bootCheck.unsupported";

/// The `accessHooks` switch waits for the target's boundary or native access release.
pub const ARTEFACTS_ACCESS_HOOKS_UNSUPPORTED: &str = "artefacts.accessHooks.unsupported";

/// `bootCheck.hooks: warn` waits for a consumer.
pub const ARTEFACTS_BOOT_CHECK_HOOKS_WARN_UNSUPPORTED: &str =
    "artefacts.bootCheck.hooks.warn.unsupported";

/// A pattern that holds every PCRE delimiter the target uses.
pub const PATTERN_DELIMITER_UNSUPPORTED: &str = "pattern.delimiter.unsupported";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[
    OPTIONS_INDENT_INVALID,
    OPTIONS_RULES_INVALID,
    OPTIONS_RESPONSES_INVALID,
    OPTIONS_FRAMEWORK_ETAG_INVALID,
    OPTIONS_BODY_VALIDATION_INVALID,
    OPTIONS_CATCH_ALL_INVALID,
    OPTIONS_LAYOUT_UNSUPPORTED,
    OPTIONS_HANDLERS_UNSUPPORTED,
    OPTIONS_NAMING_UNSUPPORTED,
    ARTEFACTS_BOOT_CHECK_UNSUPPORTED,
    ARTEFACTS_ACCESS_HOOKS_UNSUPPORTED,
    ARTEFACTS_BOOT_CHECK_HOOKS_WARN_UNSUPPORTED,
    PATTERN_DELIMITER_UNSUPPORTED,
];
