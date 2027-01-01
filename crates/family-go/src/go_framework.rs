//! What the shared files name of a target's framework.

use crate::go_file::GoImports;

/// The framework of a target, as the hooks see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoFramework<'run> {
    /// The type of the context of a request, such as `*echo.Context`.
    pub context_type: &'run str,
    /// The package of that type.
    pub context_package: GoPackage<'run>,
    /// The statement that gives the request of the context `c` the `context.Context` named `ctx`, such as
    /// `c.SetRequest(c.Request().WithContext(ctx))`.
    pub set_context: &'run str,
}

/// The import path of a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoPackage<'run> {
    /// A package of the standard library.
    Standard(&'run str),
    /// A package of a module.
    Module(&'run str),
}

impl GoPackage<'_> {
    pub(crate) fn add_to(self, imports: &mut GoImports) {
        match self {
            Self::Standard(path) => imports.standard(path),
            Self::Module(path) => imports.module(path),
        }
    }
}
