//! The TypeScript printing basics two or more generator families share.
//!
//! The planned type names and the export names of a module, the api's `index.ts`, object keys
//! and module specifiers, each written as the TypeScript families write them.

mod api_index;
mod module_specifier_literal;
mod planned_names;
mod property_key;
pub mod refusal_code;

pub use api_index::{IndexedModule, api_index_source};
pub use module_specifier_literal::module_specifier_literal;
pub use planned_names::{
    ExportNames, declared_type_identifier, require_name, type_script_identifier,
};
pub use property_key::property_key;
