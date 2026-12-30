//! The literal refusal codes of the PHP library, one `const` each, and their list.
//!
//! The codes of a form not generated yet and of an unknown value are `seampact_target`'s and
//! `seampact_plan`'s.

/// The `indent` option is not a number of spaces from 1 to 8.
pub const OPTIONS_INDENT_INVALID: &str = "options.indent.invalid";

/// The `layout` option is set; a PHP target takes no other layout than one file per class.
pub const OPTIONS_LAYOUT_UNSUPPORTED: &str = "options.layout.unsupported";

pub use seampact_plan::refusal_code::{OPTIONS_HANDLERS_UNSUPPORTED, OPTIONS_NAMING_UNSUPPORTED};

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
    OPTIONS_LAYOUT_UNSUPPORTED,
    ARTEFACTS_BOOT_CHECK_UNSUPPORTED,
    ARTEFACTS_ACCESS_HOOKS_UNSUPPORTED,
    ARTEFACTS_BOOT_CHECK_HOOKS_WARN_UNSUPPORTED,
    PATTERN_DELIMITER_UNSUPPORTED,
];
