//! The api's `index.ts`: one re-export line per module.

use seampact_target::{ImportSpecifierStyle, relative_module_specifier};

use crate::module_specifier_literal;

/// The file the specifiers are relative to.
const INDEX_FILE: &str = "index.ts";

/// A module the api index re-exports: all of it flat, all of it under a namespace, or a listed
/// set of names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IndexedModule {
    /// Every export, flat or under `namespace`.
    Whole {
        /// The module path without extension, relative to the index.
        module: String,
        /// The namespace of a role whose names repeat another module's.
        namespace: Option<String>,
    },
    /// The public names of a module with internals; an empty list writes no line.
    Listed {
        /// The module path without extension, relative to the index.
        module: String,
        /// The type names.
        type_names: Vec<String>,
        /// The value names.
        value_names: Vec<String>,
    },
}

/// The source of an api's `index.ts`, its relative imports named in `style`.
#[must_use]
pub fn api_index_source(modules: &[IndexedModule], style: ImportSpecifierStyle) -> String {
    let lines: Vec<String> = modules
        .iter()
        .map(|indexed| index_line(indexed, style))
        .collect();

    format!("{}\n", lines.join("\n"))
}

fn index_line(indexed: &IndexedModule, style: ImportSpecifierStyle) -> String {
    match indexed {
        IndexedModule::Listed {
            module,
            type_names,
            value_names,
        } => {
            let from = specifier_literal(module, style);
            let mut lines = Vec::new();

            if !type_names.is_empty() {
                lines.push(format!(
                    "export type {{ {} }} from {from};",
                    type_names.join(", ")
                ));
            }

            if !value_names.is_empty() {
                lines.push(format!(
                    "export {{ {} }} from {from};",
                    value_names.join(", ")
                ));
            }

            lines.join("\n")
        }
        IndexedModule::Whole { module, namespace } => {
            let from = specifier_literal(module, style);

            match namespace {
                Some(namespace) => format!("export * as {namespace} from {from};"),
                None => format!("export * from {from};"),
            }
        }
    }
}

fn specifier_literal(module: &str, style: ImportSpecifierStyle) -> String {
    module_specifier_literal(&relative_module_specifier(INDEX_FILE, module, style))
}
