//! The rules of each language the code model prints.

mod java;
mod php;
mod python;

pub use java::{
    JAVA, JAVA_TYPES, JavaFile, JavaTypeMapper, Presence, RecordComponent, boxed, is_decimal,
    java_classes, record_members, redacted_to_string,
};
pub(crate) use php::php_float_text;
pub use php::{
    PHP, PHP_LARAVEL, PHP_TYPES, class_constant, dumped, exported, index_of, php_doc_type,
    php_param_doc_line, php_param_type, php_property_type, variable,
};
pub(crate) use python::python_data_text;
pub use python::{PYTHON, python_float_text, python_import_groups, python_local_imports};
