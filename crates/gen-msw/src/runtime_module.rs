//! The runtime the generated handlers call, written beside them as is.

/// The runtime source, a checked TypeScript file of this crate that the generator copies.
const RUNTIME_SOURCE: &str = include_str!("../runtime/mock-runtime.ts");

/// The text of the `runtime.ts` the mocks module imports.
#[must_use]
pub fn runtime_module_source() -> String {
    RUNTIME_SOURCE.to_owned()
}
