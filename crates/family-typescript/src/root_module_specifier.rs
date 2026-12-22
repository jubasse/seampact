//! How one module at the root of the generated tree imports another.

use seampact_target::{ImportSpecifierStyle, relative_module_specifier};

use crate::{INDEX_MODULE, module_path};

/// The specifier a root module of the generated tree imports the module `module` with.
#[must_use]
pub fn root_module_specifier(module: &str, style: ImportSpecifierStyle) -> String {
    relative_module_specifier(&module_path(INDEX_MODULE), module, style)
}
