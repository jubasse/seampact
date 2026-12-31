//! The Rust server library the axum and actix-web targets share: the names of an api's module, its
//! types, and the layout of the source it writes.

mod access_types;
mod contract_module;
mod doc_comment;
mod entry_settings;
mod handlers_module;
mod hooks_module;
mod module_lints;
mod operations_module;
mod portable_pattern;
mod reader_text;
pub mod refusal_code;
mod rules_module;
mod rust_expression;
mod rust_names;
mod rust_struct;
mod rust_types;
mod rust_writer;
mod schemas_module;
mod validate_module;

pub use contract_module::{
    contract_module, field_right_params_table, is_one_text, requirement_params_table,
};
pub use entry_settings::{RustEntry, UnknownPaths, read_entry_settings};
pub use handlers_module::handlers_module;
pub use hooks_module::{HookRequest, HookRequestField, HookValue, hook_requests, hooks_module};
pub use module_lints::MODULE_LINTS;
pub use operations_module::operations_module;
pub use rules_module::{rules_module, takes_input_rules};
pub use rust_names::{
    EndpointsNames, HookMethodNames, HookNames, InputPartNames, OperationInputNames,
    OperationOutcomeNames, ResponseNames, RustNames, ScopeValueNames, rust_names,
};
pub use rust_types::RustTypes;
pub use rust_writer::{RustWriter, STRUCT_VALUE_WIDTH, string_literal};
pub use schemas_module::schemas_module;
pub use validate_module::validate_module;
