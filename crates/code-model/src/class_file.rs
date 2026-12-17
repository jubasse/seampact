//! The class names one generated file writes, and the import lines they need.

use std::collections::HashMap;

use seampact_target::CodeStyle;

use crate::language_rules::LanguageRules;
use crate::tree::{Declaration, Import, ImportKind, Item, SourceFile};

/// One generated file holding one class-like type: its namespace and the import lines its names
/// need.
///
/// A short name belongs to the first class written with it, the type itself first; a later class
/// with that short name stays fully qualified, so a written name never changes meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhpClassFile {
    // What separates the segments of a qualified name, and the extension of the file's path.
    separator: char,
    extension: &'static str,
    style: CodeStyle,
    class_name: String,
    namespace: String,
    short_name: String,
    // Each short name in use, lowercased, and the class or namespace it stands for.
    taken: HashMap<String, String>,
    // Each alias in use with what it imports, in the order imported.
    uses: Vec<(String, String)>,
    // Each function imported with `use function`.
    function_uses: Vec<String>,
}

impl PhpClassFile {
    /// The file of the class `class_name` in `rules`' language, fully qualified without a leading
    /// separator.
    #[must_use]
    pub fn new(rules: &LanguageRules, class_name: &str) -> Self {
        let separator = rules.file.namespace_separator;
        let short_name = short_name_after(separator, class_name).to_owned();
        let mut taken = HashMap::new();

        taken.insert(short_name.to_ascii_lowercase(), class_name.to_owned());

        Self {
            separator,
            extension: rules.file.extension,
            style: rules.style,
            class_name: class_name.to_owned(),
            namespace: namespace_after(separator, class_name).to_owned(),
            short_name,
            taken,
            uses: Vec::new(),
            function_uses: Vec::new(),
        }
    }

    /// The fully qualified name of the file's class.
    #[must_use]
    pub fn class_name(&self) -> &str {
        &self.class_name
    }

    /// The namespace of the file's class; empty for the global namespace.
    #[must_use]
    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    /// The short name of the file's class.
    #[must_use]
    pub fn short_name(&self) -> &str {
        &self.short_name
    }

    /// The name to write for `class_name` in this file's code and docs: its short name when
    /// free, claimed for the rest of the file (imported from another namespace), else the fully
    /// qualified name.
    pub fn name(&mut self, class_name: &str) -> String {
        let key = self.short_name_of(class_name).to_ascii_lowercase();

        let Some(claimed_by) = self.taken.get(&key) else {
            self.taken.insert(key, class_name.to_owned());

            if namespace_after(self.separator, class_name) != self.namespace {
                self.add_use(class_name.trim_start_matches(self.separator), None);
            }

            return self.short_name_of(class_name).to_owned();
        };

        if claimed_by.eq_ignore_ascii_case(class_name) {
            return self.short_name_of(claimed_by).to_owned();
        }

        self.qualified(class_name)
    }

    /// The prefix to write before the names of `namespace` in this file's code: `alias`, imported
    /// with `use <namespace> as <alias>` and claimed for the rest of the file, when that short
    /// name is free, else the fully qualified namespace.
    pub fn alias(&mut self, namespace: &str, alias: &str) -> String {
        let key = alias.to_ascii_lowercase();

        let Some(claimed_by) = self.taken.get(&key) else {
            self.taken.insert(key, namespace.to_owned());
            self.add_use(namespace.trim_start_matches(self.separator), Some(alias));

            return alias.to_owned();
        };

        if claimed_by.eq_ignore_ascii_case(namespace) {
            return alias.to_owned();
        }

        self.qualified(namespace)
    }

    /// `class_name` as a type declaration writes it (a parameter, return, extended or implemented
    /// type): [`PhpClassFile::name`], and a class below the file's own namespace that stays
    /// qualified is written relative to it (`Schemas\Task`), as Nette simplifies a type.
    pub fn type_name(&mut self, class_name: &str) -> String {
        let written = self.name(class_name);

        self.relative_type(written)
    }

    /// `class_name` as a type declaration writes it in a file that imports nothing for it: fully
    /// qualified, and relative to the file's own namespace when it is below it (`Schemas\Task`),
    /// as Nette prints a type it has no `use` for.
    #[must_use]
    pub fn unimported_type_name(&self, class_name: &str) -> String {
        self.relative_type(self.qualified(class_name))
    }

    fn relative_type(&self, written: String) -> String {
        let Some(qualified_name) = written.strip_prefix(self.separator) else {
            return written;
        };

        if self.namespace.is_empty() {
            return written;
        }

        let namespace_prefix = format!("{}{}", self.namespace, self.separator);

        match strip_prefix_ignore_case(qualified_name, &namespace_prefix) {
            Some(relative) => relative.to_owned(),
            None => written,
        }
    }

    /// Imports the function `function`, as `use function`, once.
    pub fn use_function(&mut self, function: &str) {
        let imported = function.trim_start_matches(self.separator);

        if !self.function_uses.iter().any(|known| known == imported) {
            self.function_uses.push(imported.to_owned());
        }
    }

    /// The `use` lines of the file, sorted as the 1.x printer writes them: by imported name with
    /// each backslash read as a space (ignoring case under the Pint style), a class of the file's
    /// own namespace left out.
    #[must_use]
    pub fn imports(&self) -> Vec<Import> {
        let mut sorted: Vec<&(String, String)> = self.uses.iter().collect();

        sorted.sort_by_key(|(_, imported)| self.import_order_key(imported));

        sorted
            .into_iter()
            .filter(|(alias, imported)| !self.is_in_own_namespace(alias, imported))
            .map(|(alias, imported)| Import {
                path: imported.clone(),
                alias: (self.short_name_of(imported) != alias).then(|| alias.clone()),
                kind: ImportKind::Class,
            })
            .collect()
    }

    /// The `use function` lines of the file, sorted by imported name (ignoring case under the
    /// Pint style).
    #[must_use]
    pub fn function_imports(&self) -> Vec<Import> {
        let mut sorted: Vec<&String> = self.function_uses.iter().collect();

        sorted.sort_by_key(|imported| self.function_order_key(imported));

        sorted
            .into_iter()
            .map(|imported| Import {
                path: imported.clone(),
                alias: None,
                kind: ImportKind::Function,
            })
            .collect()
    }

    /// The source file holding `declaration`: this file's namespace and the `use` lines its
    /// names need.
    #[must_use]
    pub fn source_file(&self, declaration: Declaration) -> SourceFile {
        SourceFile {
            namespace: (!self.namespace.is_empty()).then(|| self.namespace.clone()),
            doc: Vec::new(),
            import_groups: self.import_groups(),
            items: vec![Item::Declaration(declaration)],
        }
    }

    /// The relative path of the file under the output directory, from the namespace below
    /// `root_namespace`; `None` when the class is not below that namespace.
    #[must_use]
    pub fn path(&self, root_namespace: &str) -> Option<String> {
        let below_root = self.class_name.strip_prefix(root_namespace)?;
        let relative = below_root.strip_prefix(self.separator)?;

        Some(format!(
            "{}{}",
            relative.replace(self.separator, "/"),
            self.extension
        ))
    }

    // The class imports, then the function imports when there are any, one blank line apart.
    fn import_groups(&self) -> Vec<Vec<Import>> {
        let mut groups = vec![self.imports()];
        let functions = self.function_imports();

        if !functions.is_empty() {
            groups.push(functions);
        }

        groups
    }

    fn import_order_key(&self, imported: &str) -> String {
        let spaced = imported.replace(self.separator, " ");

        match self.style {
            CodeStyle::Standard => spaced,
            CodeStyle::LaravelPint => spaced.to_ascii_lowercase(),
        }
    }

    fn function_order_key(&self, imported: &str) -> String {
        match self.style {
            CodeStyle::Standard => imported.to_owned(),
            CodeStyle::LaravelPint => imported.to_ascii_lowercase(),
        }
    }

    fn add_use(&mut self, imported: &str, alias: Option<&str>) {
        let alias = alias.unwrap_or_else(|| self.short_name_of(imported));

        match self.uses.iter_mut().find(|(known, _)| known == alias) {
            Some(existing) => imported.clone_into(&mut existing.1),
            None => self.uses.push((alias.to_owned(), imported.to_owned())),
        }
    }

    // An import that resolves to the class of its own namespace is redundant.
    fn is_in_own_namespace(&self, alias: &str, imported: &str) -> bool {
        let resolved = if self.namespace.is_empty() {
            alias.to_owned()
        } else {
            format!("{}{}{alias}", self.namespace, self.separator)
        };

        resolved.eq_ignore_ascii_case(imported)
    }

    fn short_name_of<'name>(&self, class_name: &'name str) -> &'name str {
        short_name_after(self.separator, class_name)
    }

    // The name written from the root, with the separator before it.
    fn qualified(&self, name: &str) -> String {
        format!(
            "{}{}",
            self.separator,
            name.trim_start_matches(self.separator)
        )
    }
}

/// The namespace of `class_name` in `rules`' language: what precedes its last separator, empty
/// when it has none.
#[must_use]
pub(crate) fn namespace_of<'name>(rules: &LanguageRules, class_name: &'name str) -> &'name str {
    namespace_after(rules.file.namespace_separator, class_name)
}

/// The short name of `class_name` in `rules`' language: what follows its last separator, the whole
/// name when it has none.
#[must_use]
pub fn short_name_of<'name>(rules: &LanguageRules, class_name: &'name str) -> &'name str {
    short_name_after(rules.file.namespace_separator, class_name)
}

fn namespace_after(separator: char, class_name: &str) -> &str {
    class_name
        .rsplit_once(separator)
        .map_or("", |(namespace, _)| namespace)
}

fn short_name_after(separator: char, class_name: &str) -> &str {
    class_name
        .rsplit_once(separator)
        .map_or(class_name, |(_, short)| short)
}

fn strip_prefix_ignore_case<'name>(name: &'name str, prefix: &str) -> Option<&'name str> {
    let head = name.get(..prefix.len())?;

    if head.eq_ignore_ascii_case(prefix) {
        return name.get(prefix.len()..);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PHP, PHP_LARAVEL};

    const FIELD: &str = "Seampact\\Hooks\\Field";

    fn file_of(class_name: &str) -> PhpClassFile {
        PhpClassFile::new(&PHP, class_name)
    }

    fn import(path: &str) -> Import {
        Import {
            path: path.to_owned(),
            alias: None,
            kind: ImportKind::Class,
        }
    }

    #[test]
    fn a_free_short_name_is_imported() {
        let mut file = file_of("App\\Schemas\\Task");

        assert_eq!(file.name(FIELD), "Field");
        assert_eq!(file.imports(), vec![import(FIELD)]);
    }

    #[test]
    fn a_type_declaration_is_the_short_name_of_an_imported_class() {
        let mut file = file_of("App\\Symfony\\TasksRouteLoader");
        let loader = "Symfony\\Component\\Config\\Loader\\Loader";

        assert_eq!(file.type_name(loader), "Loader");
        assert_eq!(file.imports(), vec![import(loader)]);
    }

    #[test]
    fn a_type_declaration_below_the_own_namespace_is_written_relative_to_it() {
        let mut file = file_of("App\\Api\\Task");

        assert_eq!(file.type_name("App\\Api\\Schemas\\Task"), "Schemas\\Task");
        assert_eq!(file.type_name("App\\Other\\Task"), "\\App\\Other\\Task");
    }

    #[test]
    fn a_same_namespace_class_keeps_its_short_name_from_a_later_import() {
        let mut file = file_of("App\\Schemas\\Task");

        assert_eq!(file.name("App\\Schemas\\Field"), "Field");
        assert_eq!(file.name(FIELD), "\\Seampact\\Hooks\\Field");
        assert_eq!(file.imports(), Vec::new());
    }

    #[test]
    fn a_same_namespace_class_after_an_import_of_its_short_name_stays_qualified() {
        let mut file = file_of("App\\Schemas\\Task");

        assert_eq!(file.name(FIELD), "Field");
        assert_eq!(file.name("App\\Schemas\\Field"), "\\App\\Schemas\\Field");
    }

    #[test]
    fn the_types_own_short_name_is_never_imported() {
        let mut file = file_of("App\\Schemas\\Field");

        assert_eq!(file.name(FIELD), "\\Seampact\\Hooks\\Field");
        assert_eq!(file.imports(), Vec::new());
    }

    #[test]
    fn a_name_is_the_same_short_name_each_time_and_case_does_not_tell_two_names_apart() {
        let mut file = file_of("App\\Schemas\\Task");

        assert_eq!(file.name(FIELD), "Field");
        assert_eq!(file.name(FIELD), "Field");
        assert_eq!(file.name("seampact\\hooks\\FIELD"), "Field");
        assert_eq!(file.name("Other\\field"), "\\Other\\field");
    }

    #[test]
    fn a_global_class_is_imported_from_a_namespaced_file_and_not_from_the_global_one() {
        let mut namespaced = file_of("App\\Task");
        let mut global = file_of("Task");

        assert_eq!(namespaced.name("DateTimeImmutable"), "DateTimeImmutable");
        assert_eq!(namespaced.imports(), vec![import("DateTimeImmutable")]);
        assert_eq!(global.name("DateTimeImmutable"), "DateTimeImmutable");
        assert_eq!(global.imports(), Vec::new());
    }

    #[test]
    fn imports_are_sorted_with_backslashes_read_as_spaces() {
        let mut file = file_of("App\\Task");

        file.name("Vendor\\Zeta\\Zed");
        file.name("Vendor\\Alpha\\Beta\\Deep");
        file.name("Vendor\\Alpha\\Gamma");
        file.name("Vendor\\Alpha\\Beta");

        let paths: Vec<String> = file
            .imports()
            .into_iter()
            .map(|import| import.path)
            .collect();

        assert_eq!(
            paths,
            [
                "Vendor\\Alpha\\Beta",
                "Vendor\\Alpha\\Beta\\Deep",
                "Vendor\\Alpha\\Gamma",
                "Vendor\\Zeta\\Zed"
            ]
        );
    }

    #[test]
    fn imports_are_sorted_ignoring_case_under_the_pint_style_only() {
        let order_of = |rules: &LanguageRules| {
            let mut file = PhpClassFile::new(rules, "App\\Task");

            file.name("Vendor\\FormSteps");
            file.name("Vendor\\FormatRule");

            file.imports()
                .into_iter()
                .map(|import| import.path)
                .collect::<Vec<String>>()
        };

        assert_eq!(
            order_of(&PHP),
            ["Vendor\\FormSteps", "Vendor\\FormatRule"],
            "default style"
        );
        assert_eq!(
            order_of(&PHP_LARAVEL),
            ["Vendor\\FormatRule", "Vendor\\FormSteps"],
            "pint style"
        );
    }

    #[test]
    fn a_namespace_alias_is_imported_once_and_a_taken_alias_stays_qualified() {
        let mut file = file_of("App\\Task");

        assert_eq!(file.alias("Vendor\\Routing", "Routing"), "Routing");
        assert_eq!(file.alias("Vendor\\Routing", "Routing"), "Routing");
        assert_eq!(file.alias("Other\\Routing", "Routing"), "\\Other\\Routing");
        assert_eq!(file.alias("Vendor\\Http", "Web"), "Web");
        assert_eq!(
            file.imports(),
            vec![
                Import {
                    path: "Vendor\\Http".to_owned(),
                    alias: Some("Web".to_owned()),
                    kind: ImportKind::Class,
                },
                import("Vendor\\Routing"),
            ]
        );
    }

    #[test]
    fn the_path_follows_the_namespace_below_the_root() {
        let file = file_of("App\\Tasks\\Schemas\\Field");

        assert_eq!(
            file.path("App\\Tasks").as_deref(),
            Some("Schemas/Field.php")
        );
        assert_eq!(file.path("Other"), None);
        assert_eq!(file.path("App\\Tasks\\Schemas\\Field"), None);
    }
}
