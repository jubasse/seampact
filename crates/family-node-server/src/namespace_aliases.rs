//! The namespace aliases a generated module imports another module by, numbered in the order of
//! first use.

use indexmap::IndexMap;
use seampact_family_typescript::module_specifier_literal;
use seampact_target::{ExportRef, ImportSpecifierStyle, Link, import_specifier};

/// What an import line imports its namespace as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImportKind {
    /// `import * as`.
    Value,
    /// `import type * as`.
    Type,
}

impl ImportKind {
    const fn keyword(self) -> &'static str {
        match self {
            Self::Value => "import",
            Self::Type => "import type",
        }
    }
}

/// The alias of each module a file imports, in the order of first use.
#[derive(Debug, Clone)]
pub(crate) struct NamespaceAliases {
    prefix: &'static str,
    aliases: IndexMap<String, String>,
}

impl NamespaceAliases {
    /// No alias yet; the aliases are `<prefix>0`, `<prefix>1`, ...
    pub(crate) fn new(prefix: &'static str) -> Self {
        Self {
            prefix,
            aliases: IndexMap::new(),
        }
    }

    /// The alias of `module`, given the next number on first use.
    pub(crate) fn alias_of(&mut self, module: &str) -> String {
        let next_number = self.aliases.len();
        let prefix = self.prefix;

        self.aliases
            .entry(module.to_owned())
            .or_insert_with(|| format!("{prefix}{next_number}"))
            .clone()
    }

    /// One import line per alias, naming the module through `link` from `from_file`.
    pub(crate) fn lines(
        &self,
        kind: ImportKind,
        link: &Link,
        from_file: &str,
        style: ImportSpecifierStyle,
    ) -> Vec<String> {
        self.aliases
            .iter()
            .map(|(module, alias)| {
                let export_ref = ExportRef {
                    module: module.clone(),
                    export: String::new(),
                };
                let specifier = import_specifier(link, &export_ref, from_file, style);

                format!(
                    "{} * as {alias} from {};",
                    kind.keyword(),
                    module_specifier_literal(&specifier)
                )
            })
            .collect()
    }
}
