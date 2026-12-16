//! The names one generated Java file writes, and the file once its type is built.

use seampact_code_model::{Declaration, JavaFile, SourceFile, TypeNames};
use seampact_ir::{EnumId, SchemaId};

use crate::spring_layout::SpringLayout;

const PACKAGE_SEPARATOR: char = '.';

/// One generated Java type: its qualified class name and the file that holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedType {
    /// The fully qualified class name; the file is `<package as directories>/<simple name>.java`.
    pub class_name: String,
    /// The file, imports included, ready to print through the Java rules.
    pub source_file: SourceFile,
}

/// The class names of one file under construction: each class it names is written short and
/// imported, as `JavaPoet` writes it, and the schema and enum classes come from the layout.
#[derive(Clone)]
pub struct JavaFileNames<'layout, 'run> {
    layout: &'layout SpringLayout<'run>,
    class_name: String,
    file: JavaFile,
}

impl<'layout, 'run> JavaFileNames<'layout, 'run> {
    /// The names of the file of the top-level class `class_name`.
    #[must_use]
    pub fn new(layout: &'layout SpringLayout<'run>, class_name: &str) -> Self {
        Self {
            layout,
            class_name: class_name.to_owned(),
            file: JavaFile::new(class_name),
        }
    }

    /// The name to write for the class `class_name`, imported when it needs one.
    pub fn name(&mut self, class_name: &str) -> String {
        self.file.name(class_name)
    }

    /// The fully qualified class `written` stands for in this file.
    #[must_use]
    pub fn qualified_class(&self, written: &str) -> String {
        self.file.qualified_class(written)
    }

    /// The layout the classes are named by.
    #[must_use]
    pub const fn layout(&self) -> &'layout SpringLayout<'run> {
        self.layout
    }

    /// The file holding `declaration`, the top-level type of this file.
    #[must_use]
    pub fn finish(self, declaration: Declaration) -> GeneratedType {
        GeneratedType {
            source_file: self.file.source_file(declaration),
            class_name: self.class_name,
        }
    }
}

impl TypeNames for JavaFileNames<'_, '_> {
    fn schema_type(&mut self, schema: &SchemaId) -> Option<String> {
        let class_name = self.layout.schema_class(schema)?;

        Some(self.file.name(class_name))
    }

    fn enum_type(&mut self, enumeration: &EnumId) -> Option<String> {
        let class_name = self.layout.enum_class(enumeration)?;

        Some(self.file.name(class_name))
    }

    // A name with no package, such as `String`, is a builtin and is written as it is.
    fn mapped_type(&mut self, mapped: &str) -> String {
        if mapped.contains(PACKAGE_SEPARATOR) {
            return self.file.name(mapped);
        }

        mapped.to_owned()
    }
}
