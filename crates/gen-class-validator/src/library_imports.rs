//! The names a generated module takes from class-validator and class-transformer, recorded as its
//! decorators are rendered, and the import lines that bring them in.

use indexmap::IndexSet;
use seampact_family_typescript::module_specifier_literal;

const TRANSFORMER_PACKAGE: &str = "class-transformer";
const VALIDATOR_PACKAGE: &str = "class-validator";

/// The library names one module uses.
#[derive(Debug, Default)]
pub struct LibraryImports {
    validator_names: IndexSet<&'static str>,
    transformer_names: IndexSet<&'static str>,
}

impl LibraryImports {
    /// Records that the module uses `name` of class-validator and names it.
    pub fn validator(&mut self, name: &'static str) -> &'static str {
        self.validator_names.insert(name);

        name
    }

    /// Records that the module uses `name` of class-transformer and names it.
    pub fn transformer(&mut self, name: &'static str) -> &'static str {
        self.transformer_names.insert(name);

        name
    }

    /// The import lines of the names the module used, class-transformer first.
    #[must_use]
    pub fn import_lines(&self) -> String {
        [
            import_line(&self.transformer_names, TRANSFORMER_PACKAGE),
            import_line(&self.validator_names, VALIDATOR_PACKAGE),
        ]
        .into_iter()
        .filter(|line| !line.is_empty())
        .collect::<Vec<String>>()
        .join("\n")
    }
}

fn import_line(names: &IndexSet<&'static str>, module: &str) -> String {
    if names.is_empty() {
        return String::new();
    }

    let mut sorted: Vec<&str> = names.iter().copied().collect();

    sorted.sort_unstable();

    format!(
        "import {{ {} }} from {};",
        sorted.join(", "),
        module_specifier_literal(module)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_each_library_line_with_its_sorted_names_and_skips_an_empty_one() {
        let mut imports = LibraryImports::default();

        assert_eq!(imports.import_lines(), "");

        imports.validator("IsString");
        imports.validator("IsArray");
        imports.transformer("Type");

        assert_eq!(
            imports.import_lines(),
            "import { Type } from \"class-transformer\";\nimport { IsArray, IsString } from \"class-validator\";"
        );
    }
}
