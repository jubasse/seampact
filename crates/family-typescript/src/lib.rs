//! The TypeScript printing basics two or more generator families share.
//!
//! The planned type names and the export names of a module, the api's `index.ts`, object keys
//! and module specifiers, import lines, `JSDoc` text, string literals and union types, each written
//! as the TypeScript families write them.

mod api_index;
mod copied_module_source;
mod import_statement;
mod jsdoc_text;
mod json_texts;
mod module_layout;
mod module_specifier_literal;
mod planned_names;
mod property_key;
pub mod refusal_code;
mod root_module_specifier;
mod string_literal;
mod union_type;

pub use api_index::{IndexedModule, api_index_source};
pub use copied_module_source::copied_module_source;
pub use import_statement::{ImportClause, import_statement};
pub use jsdoc_text::jsdoc_text;
pub use json_texts::texts;
pub use module_layout::{INDEX_MODULE, MODULE_EXTENSION, module_file, module_path, whole_module};
pub use module_specifier_literal::module_specifier_literal;
pub use planned_names::{ExportNames, declared_type_identifier, operation_identifier};
pub use property_key::property_key;
pub use root_module_specifier::root_module_specifier;
pub use seampact_plan::{internal_naming_error, type_script_identifier};
pub use string_literal::string_literal;
pub use union_type::{NEVER_TYPE, literal_union, union_or_never};
