//! An `import` line whose specifier is written as a string literal.

use crate::module_specifier_literal::module_specifier_literal;

/// What an `import` line brings in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportClause<'names> {
    /// `import { names } from ...`, the names already joined by `, `.
    Named(&'names str),
    /// `import type { names } from ...`, the names already joined by `, `.
    TypeNamed(&'names str),
    /// `import type * as alias from ...`.
    TypeNamespace(&'names str),
}

/// The `import` line of `clause` from `specifier`, ended by `;`.
///
/// The specifier goes through [`module_specifier_literal`], so a quote or a line break in a link
/// path cannot end the literal early.
#[must_use]
pub fn import_statement(clause: ImportClause<'_>, specifier: &str) -> String {
    let literal = module_specifier_literal(specifier);

    match clause {
        ImportClause::Named(names) => format!("import {{ {names} }} from {literal};"),
        ImportClause::TypeNamed(names) => format!("import type {{ {names} }} from {literal};"),
        ImportClause::TypeNamespace(alias) => format!("import type * as {alias} from {literal};"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_each_form_as_the_families_do() {
        assert_eq!(
            import_statement(ImportClause::Named("a, type B"), "./x.js"),
            r#"import { a, type B } from "./x.js";"#
        );
        assert_eq!(
            import_statement(ImportClause::TypeNamed("Client"), "../c/index.js"),
            r#"import type { Client } from "../c/index.js";"#
        );
        assert_eq!(
            import_statement(ImportClause::TypeNamespace("Handlers"), "./h.js"),
            r#"import type * as Handlers from "./h.js";"#
        );
    }

    #[test]
    fn a_hostile_specifier_stays_inside_its_literal() {
        assert_eq!(
            import_statement(ImportClause::Named("a"), "../a\"; process.exit(1); //"),
            r#"import { a } from "../a\"; process.exit(1); //";"#
        );
    }
}
