//! The imports a framework module takes from the generated modules beside it.

use seampact_family_typescript::{ImportClause, import_statement, root_module_specifier};
use seampact_target::ImportSpecifierStyle;

use crate::boundary_files::{HOOKS_MODULE, ROUTES_MODULE};
use crate::server_types::HANDLERS_MODULE;

/// The module, below the root of the generated tree, holding the copied contract document guards.
const CONTRACT_DOCUMENT_MODULE: &str = "native-docs/contract-document";

/// The imports of the app's hooks type and of the route table.
#[must_use]
pub fn hooks_and_routes_imports(style: ImportSpecifierStyle) -> [String; 2] {
    [
        import_statement(
            ImportClause::TypeNamed("SeampactHooks"),
            &root_module_specifier(HOOKS_MODULE, style),
        ),
        import_statement(
            ImportClause::Named("CONTRACT_API, type InputRules"),
            &root_module_specifier(ROUTES_MODULE, style),
        ),
    ]
}

/// The import of the handler types, as `Handlers`.
#[must_use]
pub fn handlers_import(style: ImportSpecifierStyle) -> String {
    import_statement(
        ImportClause::TypeNamespace("Handlers"),
        &root_module_specifier(HANDLERS_MODULE, style),
    )
}

/// The import of `names` from the copied contract document guards, in a docs module.
#[must_use]
pub fn contract_document_import(names: &str, style: ImportSpecifierStyle) -> String {
    import_statement(
        ImportClause::Named(names),
        &root_module_specifier(CONTRACT_DOCUMENT_MODULE, style),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_siblings_are_imported_in_the_asked_style() {
        for (style, suffix) in [
            (ImportSpecifierStyle::Js, ".js"),
            (ImportSpecifierStyle::Extensionless, ""),
        ] {
            let mut lines = hooks_and_routes_imports(style).to_vec();

            lines.push(handlers_import(style));
            lines.push(contract_document_import("assertOpenApi31", style));

            let specifiers: Vec<&str> = lines
                .iter()
                .filter_map(|line| line.split('"').nth(1))
                .collect();

            assert_eq!(
                specifiers,
                [
                    format!("./hooks{suffix}"),
                    format!("./routes{suffix}"),
                    format!("./handlers{suffix}"),
                    format!("./native-docs/contract-document{suffix}"),
                ]
            );
        }
    }
}
