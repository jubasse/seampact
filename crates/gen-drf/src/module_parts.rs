//! The imports, items and refusals of one generated module, collected as its emitters write.

use seampact_code_model::{
    Declaration, Import, Item, Method, SourceFile, Statement, python_import_groups,
};
use seampact_family_python::module_import;
use seampact_plan::server_forms::Refusals;

/// A module being written: what it imports, what it declares and where its refusals go.
pub(crate) struct ModuleParts<'run> {
    imports: Vec<Import>,
    items: Vec<Item>,
    pub(crate) refusals: &'run mut Refusals,
}

impl<'run> ModuleParts<'run> {
    pub(crate) fn new(refusals: &'run mut Refusals) -> Self {
        Self {
            imports: Vec::new(),
            items: Vec::new(),
            refusals,
        }
    }

    /// Imports `path` under `alias` and returns the alias; a sibling module is `.name`.
    pub(crate) fn imported(&mut self, path: &str, alias: &str) -> String {
        self.imports.push(module_import(path, alias));

        alias.to_owned()
    }

    /// Adds the imports a member brought along, such as a request's deadline property.
    pub(crate) fn add_imports(&mut self, imports: &[Import]) {
        self.imports.extend(imports.iter().cloned());
    }

    pub(crate) fn declare(&mut self, declaration: Declaration) {
        self.items.push(Item::Declaration(declaration));
    }

    pub(crate) fn define(&mut self, function: Method) {
        self.items.push(Item::Function(function));
    }

    pub(crate) fn script(&mut self, statements: Vec<Statement>) {
        self.items.push(Item::Script(statements));
    }

    /// The module with its docstring, its imports grouped and its items in order.
    pub(crate) fn into_source_file(self, doc: String) -> SourceFile {
        SourceFile {
            namespace: None,
            doc: vec![doc],
            import_groups: python_import_groups(&self.imports),
            items: self.items,
        }
    }
}
