//! The guards of the framework's own document, copied into an api's output when `nativeDocs` is
//! on.

use seampact_target::GeneratedFile;

/// The directory, under an api's output, that holds the copied guards.
pub const NATIVE_DOCS_RUNTIME_DIRECTORY: &str = "native-docs";

/// The checked source of the guards, read at build time so the generator does no file I/O.
const RUNTIME_SOURCE: &str =
    include_str!("../../../packages/core/codegen-core/native-docs-runtime/contract-document.ts");

/// The file that holds the guards.
#[must_use]
pub fn native_docs_runtime_file() -> GeneratedFile {
    GeneratedFile {
        path: format!("{NATIVE_DOCS_RUNTIME_DIRECTORY}/contract-document.ts"),
        contents: RUNTIME_SOURCE.to_owned(),
    }
}
