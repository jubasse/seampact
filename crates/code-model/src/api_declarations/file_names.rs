//! The names one generated PHP file writes for the api's classes, claimed in that file.

use seampact_ir::{EnumId, SchemaId};

use crate::api_layout::ApiLayout;
use crate::php_class_file::PhpClassFile;
use crate::tree::TypeUse;
use crate::type_mapping::TypeNames;

/// The [`TypeNames`] of one file: the class of each schema and enum from the layout, the name of
/// each class written in the file claimed in it.
pub(crate) struct FileNames<'file> {
    layout: &'file ApiLayout,
    file: &'file mut PhpClassFile,
}

impl<'file> FileNames<'file> {
    pub(crate) fn new(layout: &'file ApiLayout, file: &'file mut PhpClassFile) -> Self {
        Self { layout, file }
    }
}

impl TypeNames for FileNames<'_> {
    fn schema_type(&mut self, schema: &SchemaId) -> Option<String> {
        let class = self.layout.schema_class(schema.as_str())?;

        Some(self.file.type_name(class))
    }

    fn enum_type(&mut self, enumeration: &EnumId) -> Option<String> {
        let class = self.layout.enum_class(enumeration.as_str())?;

        Some(self.file.type_name(class))
    }

    fn mapped_type(&mut self, mapped: &str) -> String {
        self.file.name(mapped)
    }
}

/// The [`TypeNames`] of a file that imports nothing: each class written fully qualified, as the
/// file's namespace lets Nette print it, so the file claims no name.
pub(crate) struct UnimportedNames<'file> {
    layout: &'file ApiLayout,
    file: &'file PhpClassFile,
}

impl<'file> UnimportedNames<'file> {
    pub(crate) fn new(layout: &'file ApiLayout, file: &'file PhpClassFile) -> Self {
        Self { layout, file }
    }
}

impl TypeNames for UnimportedNames<'_> {
    fn schema_type(&mut self, schema: &SchemaId) -> Option<String> {
        let class = self.layout.schema_class(schema.as_str())?;

        Some(self.file.unimported_type_name(class))
    }

    fn enum_type(&mut self, enumeration: &EnumId) -> Option<String> {
        let class = self.layout.enum_class(enumeration.as_str())?;

        Some(self.file.unimported_type_name(class))
    }

    fn mapped_type(&mut self, mapped: &str) -> String {
        if mapped.starts_with(|first: char| first.is_ascii_lowercase()) {
            return mapped.to_owned();
        }

        self.file.unimported_type_name(mapped)
    }
}

/// The type a declaration of the file writes for `class_name`, claimed in the file.
pub(crate) fn class_type(file: &mut PhpClassFile, class_name: &str) -> TypeUse {
    TypeUse::named(&file.type_name(class_name))
}
