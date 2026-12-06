//! The file layout every TypeScript generator shares: the extension, the index and a module's file.

use seampact_target::GeneratedFile;

use crate::api_index::IndexedModule;

/// The api's index module.
pub const INDEX_MODULE: &str = "index";

/// The extension of every generated module.
pub const MODULE_EXTENSION: &str = ".ts";

/// The path of the file `module` is written to, relative to the output root.
#[must_use]
pub fn module_path(module: &str) -> String {
    format!("{module}{MODULE_EXTENSION}")
}

/// The file of `module`, its `source` ended by a newline.
#[must_use]
pub fn module_file(module: &str, source: &str) -> GeneratedFile {
    GeneratedFile {
        path: module_path(module),
        contents: format!("{source}\n"),
    }
}

/// The index entry that re-exports every export of `module`, flat.
#[must_use]
pub fn whole_module(module: &str) -> IndexedModule {
    IndexedModule::Whole {
        module: module.to_owned(),
        namespace: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_module_path_takes_the_ts_extension() {
        assert_eq!(module_path("schemas/input"), "schemas/input.ts");
    }

    #[test]
    fn a_module_file_ends_its_source_with_a_newline() {
        let file = module_file("queries", "export {};");

        assert_eq!(file.path, "queries.ts");
        assert_eq!(file.contents, "export {};\n");
    }

    #[test]
    fn a_whole_module_has_no_namespace() {
        assert_eq!(
            whole_module("hooks"),
            IndexedModule::Whole {
                module: "hooks".to_owned(),
                namespace: None
            }
        );
    }
}
