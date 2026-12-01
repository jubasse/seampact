//! The validators a route table module imports, by namespace alias.

use seampact_target::{ImportSpecifierStyle, Link};

use crate::namespace_aliases::{ImportKind, NamespaceAliases};
use crate::route_table_source::SourceExpression;

const ALIAS_PREFIX: &str = "validators";

/// The validators modules of a module's imports, each under the alias it is first used with.
#[derive(Debug, Clone)]
pub struct ModuleImports<'link> {
    aliases: NamespaceAliases,
    link: &'link Link,
    from_file: String,
    style: ImportSpecifierStyle,
}

impl<'link> ModuleImports<'link> {
    /// The imports of the file `from_file` of the validators `link`, in `style`.
    #[must_use]
    pub fn new(link: &'link Link, from_file: &str, style: ImportSpecifierStyle) -> Self {
        Self {
            aliases: NamespaceAliases::new(ALIAS_PREFIX),
            link,
            from_file: from_file.to_owned(),
            style,
        }
    }

    /// The export `export_name` of `module` through its alias.
    pub fn expression(&mut self, module: &str, export_name: &str) -> SourceExpression {
        let alias = self.aliases.alias_of(module);

        SourceExpression::new(format!("{alias}.{export_name}"))
    }

    /// One import line per module used, in the order of first use.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.aliases
            .lines(ImportKind::Value, self.link, &self.from_file, self.style)
    }
}
