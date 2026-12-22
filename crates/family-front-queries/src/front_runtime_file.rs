//! The front runtime every generated front module of a framework imports, copied beside the
//! queries as is.

use seampact_target::GeneratedFile;

/// The module name, beside the generated queries, of the copied front runtime.
pub const FRONT_RUNTIME_MODULE: &str = "query-runtime";

/// The front runtime types every generated front module of a framework re-exports.
pub const FRONT_RUNTIME_TYPE_NAMES: [&str; 2] = ["PlainHeaders", "WithPlainHeaders"];

/// The runtime, a checked file of the TypeScript package that the generator copies.
const RUNTIME_SOURCE: &str =
    include_str!("../../../packages/core/codegen-core/front-runtime/query-runtime.ts");

/// The front runtime, copied as is beside the generated queries.
#[must_use]
pub fn front_runtime_file() -> GeneratedFile {
    GeneratedFile {
        path: format!("{FRONT_RUNTIME_MODULE}.ts"),
        contents: RUNTIME_SOURCE.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runtime_file_holds_the_checked_source() {
        let file = front_runtime_file();

        assert_eq!(file.path, "query-runtime.ts");
        assert!(file.contents.contains("export function nextPageRequest"));
    }
}
