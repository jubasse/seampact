//! The import of a module under the private alias every generated Python module uses.

use seampact_code_model::{Import, ImportKind};

/// The alias of the `typing` module.
pub(crate) const TYPING_ALIAS: &str = "_typing";

/// `import path as alias`, so no framework name sits bare beside the contract's names.
pub(crate) fn module_import(path: &str, alias: &str) -> Import {
    Import {
        path: path.to_owned(),
        alias: Some(alias.to_owned()),
        kind: ImportKind::Class,
    }
}
