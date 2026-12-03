//! The generated module the `VineJS` validators share: a checked source of the package, copied as
//! it is.

/// The module name of the support source, under the validators directory.
pub const VINE_SUPPORT_MODULE: &str = "vine-support";

/// The support module's export that wraps a rendered shape.
pub const VINE_STANDARD_SCHEMA: &str = "vineStandardSchema";

/// The support source.
pub const VINE_SUPPORT_SOURCE: &str =
    include_str!("../../../../packages/targets/codegen-adonis/runtime/vine-support.ts");
