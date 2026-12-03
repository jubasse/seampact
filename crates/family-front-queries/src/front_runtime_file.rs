//! The front runtime every generated front module of a framework imports, copied beside the
//! queries as is.

use seampact_target::GeneratedFile;

/// The module name, beside the generated queries, of the copied front runtime.
pub const FRONT_RUNTIME_MODULE: &str = "query-runtime";

/// The suffix of a relative import between generated front modules.
pub const FRONT_MODULE_SUFFIX: &str = ".js";

/// How a generated front module imports the copied front runtime: `./<module><suffix>`.
pub const FRONT_RUNTIME_SPECIFIER: &str = "./query-runtime.js";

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
    fn the_runtime_specifier_names_the_runtime_module_with_the_module_suffix() {
        assert_eq!(
            FRONT_RUNTIME_SPECIFIER,
            format!("./{FRONT_RUNTIME_MODULE}{FRONT_MODULE_SUFFIX}")
        );
    }

    #[test]
    fn the_runtime_file_holds_the_checked_source() {
        let file = front_runtime_file();

        assert_eq!(file.path, "query-runtime.ts");
        assert!(file.contents.contains("export function nextPageRequest"));
    }
}
