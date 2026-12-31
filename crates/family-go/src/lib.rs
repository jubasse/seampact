//! The Go server library the echo and gin targets share: the names of an api's package, its types,
//! and the layout of the source it writes.

mod aligned_rows;
mod check_functions;
mod checks_module;
mod clone_functions;
mod contract_tables;
mod doc_comment;
mod errors_module;
mod go_file;
mod go_literal;
mod go_names;
mod go_pattern;
mod go_types;
mod go_value;
mod go_writer;
mod handlers_module;
mod hook_names;
mod name_scope;
mod new_checks;
mod operation_names;
mod operations_module;
mod reached_schemas;
mod redaction;
mod rules_module;
mod schemas_module;
mod value_walk;

pub use check_functions::CheckFunctions;
pub use checks_module::ReadFunctions;
pub use clone_functions::CloneFunctions;
pub use contract_tables::contract_tables;
pub use doc_comment::{declaration_comment, doc_comment};
pub use errors_module::errors_module;
pub use go_file::{GoImports, go_file};
pub use go_literal::{string_literal, struct_tag};
pub use go_names::{GoNames, go_names};
pub use go_types::{GoTypes, RUNTIME_PACKAGE};
pub use go_value::{keyed_value, one_line_value, one_per_line};
pub use go_writer::{GoConstant, GoField, GoWriter};
pub use handlers_module::handlers_module;
pub use hook_names::{HookMethodNames, HookNames};
pub use new_checks::write_new_checks;
pub use operation_names::{MemberNames, OperationNames, ResponseNames};
pub use operations_module::{ServerPackage, operations_module};
pub use rules_module::rules_module;
pub use schemas_module::schemas_module;
pub use value_walk::Place;
