//! The runtime the generated handlers call, written beside them as is.

/// The runtime source, a checked file of the TypeScript package that the generator copies.
const RUNTIME_SOURCE: &str =
    include_str!("../../../packages/targets/codegen-msw/runtime/mock-runtime.ts");

/// The text of the `runtime.ts` the mocks module imports.
#[must_use]
pub fn runtime_module_source() -> String {
    RUNTIME_SOURCE.to_owned()
}
