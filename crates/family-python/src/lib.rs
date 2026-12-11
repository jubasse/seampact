//! The Python server library every Python target shares: the names of an api's package and the
//! declarations it builds over the code model.

mod boot_check_hooks;
mod class_parts;
mod contract_module;
mod credentials_classes;
mod declaration_idioms;
mod input_schemas;
mod matrix_row;
mod module_imports;
mod native_docs_file;
mod number_literal;
mod operation_layout;
mod operation_types;
mod placement_lines;
mod pydantic_forms;
mod pydantic_layout;
mod pydantic_models;
mod python_names;
mod redacted_reprs;
mod request_deadline;
mod routes;

pub use boot_check_hooks::hooks_fail_the_boot;
pub use class_parts::{class_declaration, constant, field, generic};
pub use contract_module::{ContractModuleInput, contract_module};
pub use credentials_classes::{CredentialsNames, credentials_class, identity_credentials};
pub use declaration_idioms::{frozen_dataclass, frozen_keyword_dataclass};
pub use input_schemas::{
    INPUT_PARTS, PROOFS_PART, input_schema_id, proof_models, with_input_schemas,
};
pub use matrix_row::{MATRIX_ROW_MISSING, refuse_missing_matrix_row};
pub use module_imports::{ABC_ALIAS, TYPING_ALIAS, module_import};
pub use native_docs_file::{
    FrameworkDocument, NATIVE_DOCS_FILE, native_docs_file, reached_components,
};
pub use operation_layout::{OperationTypeNames, OperationTypesLayout, RequestAddition};
pub use operation_types::{OperationTypesInput, operation_types_module};
pub use placement_lines::{
    add_operation_call, credentials_types, operation_types_arguments, tuple_literal,
    unexpected_error_listener,
};
pub use pydantic_forms::refuse_unserved_forms;
pub use pydantic_layout::api_layout;
pub use pydantic_models::{RulesMode, pydantic_schemas_module};
pub use python_names::{ApiNames, api_names, member_identifier, part_attributes};
pub use request_deadline::deadline_addition;
pub use routes::{RouteEntry, RouteSegment, route_table};
