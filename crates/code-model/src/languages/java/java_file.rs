//! The class names one generated Java file writes, and the imports they need.

use std::collections::{BTreeSet, HashMap};

use crate::tree::{Declaration, Import, ImportKind, Item, SourceFile};

const SEPARATOR: char = '.';
const IMPLICIT_PACKAGE: &str = "java.lang";

/// One Java file holding one top-level type: its package, and the imports its names need.
///
/// A short name belongs to the first class written with it, the type itself first; a later class
/// with that short name stays fully qualified. A class of `java.lang` or of the file's own
/// package needs no import, as `JavaPoet` writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaFile {
    package: String,
    taken: HashMap<String, String>,
    imports: BTreeSet<String>,
}

impl JavaFile {
    /// The file of the top-level class `class_name`, fully qualified.
    #[must_use]
    pub fn new(class_name: &str) -> Self {
        let (package, top_level) = split_top_level(class_name);
        let short_name = top_level.rsplit(SEPARATOR).next().unwrap_or(top_level);
        let mut taken = HashMap::new();

        taken.insert(short_name.to_owned(), top_level.to_owned());

        Self {
            package: package.to_owned(),
            taken,
            imports: BTreeSet::new(),
        }
    }

    /// The package of the file.
    #[must_use]
    pub fn package(&self) -> &str {
        &self.package
    }

    /// The name to write for `class_name`, a class or a class nested in one (`a.b.Outer.Inner`):
    /// the short name when free, imported when it is of another package, else fully qualified.
    pub fn name(&mut self, class_name: &str) -> String {
        let (package, top_level) = split_top_level(class_name);
        let nested = class_name
            .strip_prefix(top_level)
            .unwrap_or_default()
            .to_owned();
        let short_name = top_level.rsplit(SEPARATOR).next().unwrap_or(top_level);

        match self.taken.get(short_name) {
            Some(claimed_by) if claimed_by == top_level => format!("{short_name}{nested}"),
            Some(_) => class_name.to_owned(),
            None => {
                self.taken
                    .insert(short_name.to_owned(), top_level.to_owned());

                if package != self.package && package != IMPLICIT_PACKAGE {
                    self.imports.insert(top_level.to_owned());
                }

                format!("{short_name}{nested}")
            }
        }
    }

    /// The fully qualified class `written` stands for in this file: a short name this file
    /// claimed (with its nested classes), else `written` itself, a name already qualified.
    #[must_use]
    pub fn qualified_class(&self, written: &str) -> String {
        let (first, nested) = match written.find(SEPARATOR) {
            Some(position) => written.split_at(position),
            None => (written, ""),
        };

        match self.taken.get(first) {
            Some(top_level) => format!("{top_level}{nested}"),
            None => written.to_owned(),
        }
    }

    /// The import lines of the file, in the order `JavaPoet` writes them.
    #[must_use]
    pub fn imports(&self) -> Vec<Import> {
        self.imports
            .iter()
            .map(|path| Import {
                path: path.clone(),
                alias: None,
                kind: ImportKind::Class,
            })
            .collect()
    }

    /// The source file holding `declaration`.
    #[must_use]
    pub fn source_file(&self, declaration: Declaration) -> SourceFile {
        SourceFile {
            namespace: (!self.package.is_empty()).then(|| self.package.clone()),
            doc: Vec::new(),
            import_groups: vec![self.imports()],
            items: vec![Item::Declaration(declaration)],
        }
    }
}

// The package and the top-level class of a qualified name: a segment starting with an upper-case
// letter ends the package, and what follows it is nested.
fn split_top_level(class_name: &str) -> (&str, &str) {
    let mut end = class_name.len();
    let mut offset = 0;

    for segment in class_name.split(SEPARATOR) {
        let is_class = segment.chars().next().is_some_and(char::is_uppercase);

        offset += segment.len();

        if is_class {
            end = offset;

            break;
        }

        offset += SEPARATOR.len_utf8();
    }

    let top_level = class_name.get(..end).unwrap_or(class_name);
    let package_end = top_level.rfind(SEPARATOR).unwrap_or(0);
    let package = top_level.get(..package_end).unwrap_or_default();

    (package, top_level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_lang_and_own_package_classes_need_no_import_and_others_are_sorted() {
        let mut file = JavaFile::new("com.example.api.GetTaskResult");

        assert_eq!(file.name("java.lang.String"), "String");
        assert_eq!(file.name("com.example.api.GetTaskErrors"), "GetTaskErrors");
        assert_eq!(file.name("jakarta.validation.Valid"), "Valid");
        assert_eq!(file.name("com.example.api.schemas.Task"), "Task");
        assert_eq!(
            file.name("com.example.api.GetTaskResult.Status200"),
            "GetTaskResult.Status200"
        );

        let imports: Vec<String> = file
            .imports()
            .into_iter()
            .map(|import| import.path)
            .collect();

        assert_eq!(
            imports,
            ["com.example.api.schemas.Task", "jakarta.validation.Valid"]
        );
    }

    #[test]
    fn a_second_class_with_a_taken_short_name_stays_qualified() {
        let mut file = JavaFile::new("com.example.api.Task");

        assert_eq!(
            file.name("com.example.api.schemas.Task"),
            "com.example.api.schemas.Task"
        );
        assert_eq!(file.name("com.example.api.Task"), "Task");
        assert_eq!(file.imports(), Vec::new());
    }
}
