//! The runtime the generated client calls, written beside it as is.

/// The runtime source, a checked file of the TypeScript package that the generator copies.
const RUNTIME_SOURCE: &str =
    include_str!("../../../packages/targets/codegen-fetch/runtime/client-runtime.ts");

/// The text of the `runtime.ts` the client module imports.
#[must_use]
pub fn runtime_module_source() -> String {
    RUNTIME_SOURCE.to_owned()
}
