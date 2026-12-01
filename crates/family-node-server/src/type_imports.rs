//! The types a handler module imports, by namespace alias.

use seampact_target::{ExportRef, ImportSpecifierStyle, Link};

use crate::namespace_aliases::{ImportKind, NamespaceAliases};

const ALIAS_PREFIX: &str = "types";

/// The types modules of a module's imports, each under the alias it is first used with.
#[derive(Debug, Clone)]
pub struct TypeImports<'link> {
    aliases: NamespaceAliases,
    link: &'link Link,
    from_file: String,
    style: ImportSpecifierStyle,
}

impl<'link> TypeImports<'link> {
    /// The imports of the file `from_file` of the types `link`, in `style`.
    #[must_use]
    pub fn new(link: &'link Link, from_file: &str, style: ImportSpecifierStyle) -> Self {
        Self {
            aliases: NamespaceAliases::new(ALIAS_PREFIX),
            link,
            from_file: from_file.to_owned(),
            style,
        }
    }

    /// The type `reference` names, through its module's alias.
    pub fn reference(&mut self, reference: &ExportRef) -> String {
        let alias = self.aliases.alias_of(&reference.module);

        format!("{alias}.{}", reference.export)
    }

    /// One import line per module used, in the order of first use.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.aliases
            .lines(ImportKind::Type, self.link, &self.from_file, self.style)
    }
}
