//! The text of one validators module: its library import, what it imports beside it, and its
//! declarations.

use indexmap::IndexSet;
use seampact_family_typescript::module_specifier_literal;
use seampact_js::cmp_utf16;
use seampact_target::{ImportSpecifierStyle, relative_module_specifier};

use crate::layout::{MODULE_EXTENSION, WIRE_CHECKS_MODULE};
use crate::wire_checks::WireCheck;

/// A module imported whole under a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamespaceImport {
    /// The name the module is imported as.
    pub name: String,
    /// The module path, without extension, relative to the output root.
    pub module: String,
}

/// A module's declarations and what it imports beside its validator library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleSource {
    /// The declarations, each written before the next after a blank line.
    pub declarations: Vec<String>,
    /// The wire checks the declarations call.
    pub wire_checks: IndexSet<WireCheck>,
    /// The modules imported whole.
    pub namespaces: Vec<NamespaceImport>,
}

/// The file contents of a module, its validator library import first, or `None` when it
/// declares nothing.
#[must_use]
pub fn module_contents(
    module: &str,
    source: &ModuleSource,
    library_import: &str,
    style: ImportSpecifierStyle,
) -> Option<String> {
    if source.declarations.is_empty() {
        return None;
    }

    let mut imports = vec![library_import.to_owned()];

    if !source.wire_checks.is_empty() {
        let mut names: Vec<&str> = source
            .wire_checks
            .iter()
            .map(|check| check.name())
            .collect();

        names.sort_by(|left, right| cmp_utf16(left, right));

        imports.push(format!(
            "import {{ {} }} from {};",
            names.join(", "),
            module_specifier_literal(&relative_module_specifier(
                module,
                WIRE_CHECKS_MODULE,
                style
            ))
        ));
    }

    for namespace in &source.namespaces {
        imports.push(format!(
            "import * as {} from {};",
            namespace.name,
            module_specifier_literal(&relative_module_specifier(module, &namespace.module, style))
        ));
    }

    let mut blocks = vec![imports.join("\n")];

    blocks.extend(source.declarations.iter().cloned());

    Some(format!("{}\n", blocks.join("\n\n")))
}

/// The path of the file a module is written to.
#[must_use]
pub fn module_path(module: &str) -> String {
    format!("{module}{MODULE_EXTENSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARY_IMPORT: &str = "import { z } from \"zod\";";

    fn source(declarations: &[&str]) -> ModuleSource {
        ModuleSource {
            declarations: declarations.iter().map(|text| (*text).to_owned()).collect(),
            wire_checks: IndexSet::new(),
            namespaces: Vec::new(),
        }
    }

    #[test]
    fn a_module_with_no_declaration_has_no_contents() {
        assert_eq!(
            module_contents(
                "schemas/input",
                &source(&[]),
                LIBRARY_IMPORT,
                ImportSpecifierStyle::Js
            ),
            None
        );
    }

    #[test]
    fn writes_the_library_import_then_the_declarations_after_blank_lines() {
        let contents = module_contents(
            "schemas/input",
            &source(&["export const A = 1;", "export const B = 2;"]),
            LIBRARY_IMPORT,
            ImportSpecifierStyle::Js,
        );

        assert_eq!(
            contents.as_deref(),
            Some("import { z } from \"zod\";\n\nexport const A = 1;\n\nexport const B = 2;\n")
        );
    }

    #[test]
    fn imports_the_wire_checks_sorted_and_the_namespaces_in_the_style() {
        let mut with_imports = source(&["export const A = 1;"]);

        with_imports.wire_checks = IndexSet::from([
            WireCheck::IsIntegerMultiple,
            WireCheck::CodePointLength,
            WireCheck::IsDateTime,
        ]);
        with_imports.namespaces = vec![NamespaceImport {
            name: "inputSchemas".to_owned(),
            module: "schemas/input".to_owned(),
        }];

        let contents = module_contents(
            "operations/input",
            &with_imports,
            LIBRARY_IMPORT,
            ImportSpecifierStyle::Extensionless,
        );

        assert_eq!(
            contents.as_deref(),
            Some(
                "import { z } from \"zod\";\n\
                 import { codePointLength, isDateTime, isIntegerMultiple } from \"../wire-checks\";\n\
                 import * as inputSchemas from \"../schemas/input\";\n\n\
                 export const A = 1;\n"
            )
        );
    }

    #[test]
    fn a_module_path_takes_the_ts_extension() {
        assert_eq!(module_path("schemas/input"), "schemas/input.ts");
    }
}
