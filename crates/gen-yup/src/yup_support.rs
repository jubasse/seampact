//! The generated module the yup validators share: the unknown keys check of input objects, the
//! multiple-of check, and the Standard Schema that validates an operation's request and names
//! each issue by its contract rule, the convention a server boundary renders (`code: "custom"`
//! with `params.rule`).

use seampact_family_typescript::{module_path, module_specifier_literal};
use seampact_family_validators::LibraryModuleSource;
use seampact_target::{ImportSpecifierStyle, relative_module_specifier};

use crate::layout::YUP_IMPORT;

/// The module path of the shared support, without extension.
pub const YUP_SUPPORT_MODULE: &str = "yup-support";

/// The export that refuses the keys an input object does not declare.
pub const UNKNOWN_KEYS_TEST: &str = "unknownKeysTest";

/// The export that wraps a yup schema as a Standard Schema.
pub const STANDARD_SCHEMA_OF: &str = "standardSchemaOf";

/// The source of the support module. yup writes an error path as `a.b[0]["c.d"]`: a name with a
/// dot is bracketed, an index is `[n]`. The generator refuses a name with `"`, `[` or `]`, which
/// would make the path ambiguous, so the split in it is exact.
pub const YUP_SUPPORT_SOURCE: &str = include_str!("yup_support_module.txt");

/// The yup import of a module, then the import of the support names it uses.
pub fn library_imports(
    module: &str,
    source: &LibraryModuleSource,
    style: ImportSpecifierStyle,
) -> String {
    if source.support_names.is_empty() {
        return YUP_IMPORT.to_owned();
    }

    let specifier = relative_module_specifier(&module_path(module), YUP_SUPPORT_MODULE, style);
    let mut names: Vec<&str> = source.support_names.iter().copied().collect();

    names.sort_unstable();

    format!(
        "{YUP_IMPORT}\nimport {{ {} }} from {};",
        names.join(", "),
        module_specifier_literal(&specifier)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_support_source_declares_the_two_exports_the_modules_import() {
        assert!(YUP_SUPPORT_SOURCE.contains(&format!("export const {UNKNOWN_KEYS_TEST}:")));
        assert!(YUP_SUPPORT_SOURCE.contains(&format!("export function {STANDARD_SCHEMA_OF}(")));
    }
}
