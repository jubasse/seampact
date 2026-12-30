//! The literal refusal codes of the Python library, one `const` each, and their list.
//!
//! The codes of a form not generated yet and of an unknown value are `seampact_target`'s and
//! `seampact_plan`'s; `options.layout.unsupported` is in the PHP library's list, the
//! same literal on both languages; `options.handlers.unsupported` and `options.naming.unsupported` in the plan's.

pub use crate::matrix_row::MATRIX_ROW_MISSING;
pub use crate::python_options::{
    OPTIONS_HANDLERS_UNSUPPORTED, OPTIONS_INDENT_UNSUPPORTED, OPTIONS_LAYOUT_UNSUPPORTED,
    OPTIONS_NAMING_UNSUPPORTED,
};

/// Every literal code of the Python library, in declaration order: the list each Python
/// target's metadata names among its `shared` lists.
pub const ALL: &[&str] = &[MATRIX_ROW_MISSING, OPTIONS_INDENT_UNSUPPORTED];
