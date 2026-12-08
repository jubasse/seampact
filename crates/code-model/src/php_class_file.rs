//! The class names one generated PHP file writes, and the `use` lines they need.

use std::collections::HashMap;

use crate::tree::{Declaration, Import, ImportKind, Item, SourceFile};

const NAMESPACE_SEPARATOR: char = '\\';
const PHP_FILE_EXTENSION: &str = ".php";

/// One generated PHP file holding one class-like type: its namespace and the `use` lines its
/// names need.
///
/// A short name belongs to the first class written with it, the type itself first; a later class
/// with that short name stays fully qualified, so a written name never changes meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhpClassFile {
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
    /// The file of the class `class_name`, fully qualified without a leading backslash.
    #[must_use]
    pub fn new(class_name: &str) -> Self {
        let short_name = short_name_of(class_name).to_owned();
        let mut taken = HashMap::new();

        taken.insert(short_name.to_ascii_lowercase(), class_name.to_owned());

        Self {
            class_name: class_name.to_owned(),
            namespace: namespace_of(class_name).to_owned(),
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
        let key = short_name_of(class_name).to_ascii_lowercase();

        let Some(claimed_by) = self.taken.get(&key) else {
            self.taken.insert(key, class_name.to_owned());

            if namespace_of(class_name) != self.namespace {
                self.add_use(class_name.trim_start_matches(NAMESPACE_SEPARATOR), None);
            }

            return short_name_of(class_name).to_owned();
        };

        if claimed_by.eq_ignore_ascii_case(class_name) {
            return short_name_of(claimed_by).to_owned();
        }

        qualified(class_name)
    }

    /// The prefix to write before the names of `namespace` in this file's code: `alias`, imported
    /// with `use <namespace> as <alias>` and claimed for the rest of the file, when that short
    /// name is free, else the fully qualified namespace.
    pub fn alias(&mut self, namespace: &str, alias: &str) -> String {
        let key = alias.to_ascii_lowercase();

        let Some(claimed_by) = self.taken.get(&key) else {
            self.taken.insert(key, namespace.to_owned());
            self.add_use(
                namespace.trim_start_matches(NAMESPACE_SEPARATOR),
                Some(alias),
            );

            return alias.to_owned();
        };

        if claimed_by.eq_ignore_ascii_case(namespace) {
            return alias.to_owned();
        }

        qualified(namespace)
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
        self.relative_type(qualified(class_name))
    }

    fn relative_type(&self, written: String) -> String {
        let Some(qualified_name) = written.strip_prefix(NAMESPACE_SEPARATOR) else {
            return written;
        };

        if self.namespace.is_empty() {
            return written;
        }

        let namespace_prefix = format!("{}{NAMESPACE_SEPARATOR}", self.namespace);

        match strip_prefix_ignore_case(qualified_name, &namespace_prefix) {
            Some(relative) => relative.to_owned(),
            None => written,
        }
    }

    /// Imports the function `function`, as `use function`, once.
    pub fn use_function(&mut self, function: &str) {
        let imported = function.trim_start_matches(NAMESPACE_SEPARATOR);

        if !self.function_uses.iter().any(|known| known == imported) {
            self.function_uses.push(imported.to_owned());
        }
    }

    /// The `use` lines of the file, sorted as the 1.x printer writes them: by imported name with
    /// each backslash read as a space, a class of the file's own namespace left out.
    #[must_use]
    pub fn imports(&self) -> Vec<Import> {
        let mut sorted: Vec<&(String, String)> = self.uses.iter().collect();

        sorted.sort_by_key(|(_, imported)| imported.replace(NAMESPACE_SEPARATOR, " "));

        sorted
            .into_iter()
            .filter(|(alias, imported)| !self.is_in_own_namespace(alias, imported))
            .map(|(alias, imported)| Import {
                path: imported.clone(),
                alias: (short_name_of(imported) != alias).then(|| alias.clone()),
                kind: ImportKind::Class,
            })
            .collect()
    }

    /// The `use function` lines of the file, sorted by imported name.
    #[must_use]
    pub fn function_imports(&self) -> Vec<Import> {
        let mut sorted: Vec<&String> = self.function_uses.iter().collect();

        sorted.sort();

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
        let relative = below_root.strip_prefix(NAMESPACE_SEPARATOR)?;

        Some(format!(
            "{}{PHP_FILE_EXTENSION}",
            relative.replace(NAMESPACE_SEPARATOR, "/")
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

    fn add_use(&mut self, imported: &str, alias: Option<&str>) {
        let alias = alias.unwrap_or_else(|| short_name_of(imported));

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
            format!("{}{NAMESPACE_SEPARATOR}{alias}", self.namespace)
        };

        resolved.eq_ignore_ascii_case(imported)
    }
}

/// The namespace of `class_name`: what precedes its last backslash, empty when it has none.
#[must_use]
pub(crate) fn namespace_of(class_name: &str) -> &str {
    class_name
        .rsplit_once(NAMESPACE_SEPARATOR)
        .map_or("", |(namespace, _)| namespace)
}

/// The short name of `class_name`: what follows its last backslash, the whole name when it has
/// none.
#[must_use]
pub fn short_name_of(class_name: &str) -> &str {
    class_name
        .rsplit_once(NAMESPACE_SEPARATOR)
        .map_or(class_name, |(_, short)| short)
}

fn strip_prefix_ignore_case<'name>(name: &'name str, prefix: &str) -> Option<&'name str> {
    let head = name.get(..prefix.len())?;

    if head.eq_ignore_ascii_case(prefix) {
        return name.get(prefix.len()..);
    }

    None
}

fn qualified(name: &str) -> String {
    format!(
        "{NAMESPACE_SEPARATOR}{}",
        name.trim_start_matches(NAMESPACE_SEPARATOR)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: &str = "Seampact\\Hooks\\Field";

    fn import(path: &str) -> Import {
        Import {
            path: path.to_owned(),
            alias: None,
            kind: ImportKind::Class,
        }
    }

    #[test]
    fn a_free_short_name_is_imported() {
        let mut file = PhpClassFile::new("App\\Schemas\\Task");

        assert_eq!(file.name(FIELD), "Field");
        assert_eq!(file.imports(), vec![import(FIELD)]);
    }

    #[test]
    fn a_type_declaration_is_the_short_name_of_an_imported_class() {
        let mut file = PhpClassFile::new("App\\Symfony\\TasksRouteLoader");
        let loader = "Symfony\\Component\\Config\\Loader\\Loader";

        assert_eq!(file.type_name(loader), "Loader");
        assert_eq!(file.imports(), vec![import(loader)]);
    }

    #[test]
    fn a_type_declaration_below_the_own_namespace_is_written_relative_to_it() {
        let mut file = PhpClassFile::new("App\\Api\\Task");

        assert_eq!(file.type_name("App\\Api\\Schemas\\Task"), "Schemas\\Task");
        assert_eq!(file.type_name("App\\Other\\Task"), "\\App\\Other\\Task");
    }

    #[test]
    fn a_same_namespace_class_keeps_its_short_name_from_a_later_import() {
        let mut file = PhpClassFile::new("App\\Schemas\\Task");

        assert_eq!(file.name("App\\Schemas\\Field"), "Field");
        assert_eq!(file.name(FIELD), "\\Seampact\\Hooks\\Field");
        assert_eq!(file.imports(), Vec::new());
    }

    #[test]
    fn a_same_namespace_class_after_an_import_of_its_short_name_stays_qualified() {
        let mut file = PhpClassFile::new("App\\Schemas\\Task");

        assert_eq!(file.name(FIELD), "Field");
        assert_eq!(file.name("App\\Schemas\\Field"), "\\App\\Schemas\\Field");
    }

    #[test]
    fn the_types_own_short_name_is_never_imported() {
        let mut file = PhpClassFile::new("App\\Schemas\\Field");

        assert_eq!(file.name(FIELD), "\\Seampact\\Hooks\\Field");
        assert_eq!(file.imports(), Vec::new());
    }

    #[test]
    fn a_name_is_the_same_short_name_each_time_and_case_does_not_tell_two_names_apart() {
        let mut file = PhpClassFile::new("App\\Schemas\\Task");

        assert_eq!(file.name(FIELD), "Field");
        assert_eq!(file.name(FIELD), "Field");
        assert_eq!(file.name("seampact\\hooks\\FIELD"), "Field");
        assert_eq!(file.name("Other\\field"), "\\Other\\field");
    }

    #[test]
    fn a_global_class_is_imported_from_a_namespaced_file_and_not_from_the_global_one() {
        let mut namespaced = PhpClassFile::new("App\\Task");
        let mut global = PhpClassFile::new("Task");

        assert_eq!(namespaced.name("DateTimeImmutable"), "DateTimeImmutable");
        assert_eq!(namespaced.imports(), vec![import("DateTimeImmutable")]);
        assert_eq!(global.name("DateTimeImmutable"), "DateTimeImmutable");
        assert_eq!(global.imports(), Vec::new());
    }

    #[test]
    fn imports_are_sorted_with_backslashes_read_as_spaces() {
        let mut file = PhpClassFile::new("App\\Task");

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
    fn a_namespace_alias_is_imported_once_and_a_taken_alias_stays_qualified() {
        let mut file = PhpClassFile::new("App\\Task");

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
        let file = PhpClassFile::new("App\\Tasks\\Schemas\\Field");

        assert_eq!(
            file.path("App\\Tasks").as_deref(),
            Some("Schemas/Field.php")
        );
        assert_eq!(file.path("Other"), None);
        assert_eq!(file.path("App\\Tasks\\Schemas\\Field"), None);
    }
}
