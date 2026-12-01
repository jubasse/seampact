//! The api index: each schema module under its direction's namespace, the operation input
//! validators flat.

use seampact_family_typescript::{IndexedModule, api_index_source};
use seampact_plan::SchemaDirection;
use seampact_target::{GeneratedFile, ImportSpecifierStyle};

use crate::layout::{INDEX_MODULE, OPERATION_INPUT_MODULE, schema_module, schema_namespace};
use crate::module_source::module_path;

const SCHEMA_DIRECTIONS: [SchemaDirection; 2] = [SchemaDirection::Input, SchemaDirection::Output];

/// The index of the api, `import * as Tasks from "<out>/index.js"` reaches every name;
/// `wire-checks` stays internal. No file when no module was written.
#[must_use]
pub fn index_file(files: &[GeneratedFile], style: ImportSpecifierStyle) -> Vec<GeneratedFile> {
    let is_written = |module: &str| {
        let path = module_path(module);

        files.iter().any(|file| file.path == path)
    };
    let mut modules: Vec<IndexedModule> = SCHEMA_DIRECTIONS
        .into_iter()
        .filter(|direction| is_written(schema_module(*direction)))
        .map(|direction| IndexedModule::Whole {
            module: schema_module(direction).to_owned(),
            namespace: Some(schema_namespace(direction).to_owned()),
        })
        .collect();

    if is_written(OPERATION_INPUT_MODULE) {
        modules.push(IndexedModule::Whole {
            module: OPERATION_INPUT_MODULE.to_owned(),
            namespace: None,
        });
    }

    if modules.is_empty() {
        return Vec::new();
    }

    vec![GeneratedFile {
        path: module_path(INDEX_MODULE),
        contents: api_index_source(&modules, style),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> GeneratedFile {
        GeneratedFile {
            path: path.to_owned(),
            contents: String::new(),
        }
    }

    #[test]
    fn no_module_written_has_no_index() {
        assert_eq!(
            index_file(&[file("wire-checks.ts")], ImportSpecifierStyle::Js),
            []
        );
    }

    #[test]
    fn groups_each_schema_module_by_direction_and_lists_the_operations_flat() {
        let files = [
            file("schemas/output.ts"),
            file("operations/input.ts"),
            file("schemas/input.ts"),
        ];

        let index = index_file(&files, ImportSpecifierStyle::Js);

        assert_eq!(index.len(), 1);
        assert_eq!(index[0].path, "index.ts");
        assert_eq!(
            index[0].contents,
            "export * as inputSchemas from \"./schemas/input.js\";\n\
             export * as outputSchemas from \"./schemas/output.js\";\n\
             export * from \"./operations/input.js\";\n"
        );
    }

    #[test]
    fn skips_the_direction_with_no_module() {
        let index = index_file(
            &[file("schemas/output.ts")],
            ImportSpecifierStyle::Extensionless,
        );

        assert_eq!(
            index[0].contents,
            "export * as outputSchemas from \"./schemas/output\";\n"
        );
    }
}
