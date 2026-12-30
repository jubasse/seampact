//! The lints a generated module allows, whatever its framework.

/// The first lines of the `mod.rs` of an api.
///
/// An app uses a part of the module, and its contract gives the names of its methods and the
/// names and sizes of its enums.
pub const MODULE_LINTS: &str = "\
#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::upper_case_acronyms
)]
#![allow(clippy::wrong_self_convention)]
#![allow(dead_code, unused_imports)]
";
