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
mod placement_parts;
mod pydantic_forms;
mod pydantic_layout;
mod pydantic_models;
mod python_artefacts;
mod python_files;
mod python_framework;
mod python_names;
mod python_options;
mod python_server;
mod redacted_reprs;
pub mod refusal_code;
mod request_deadline;
mod route_helpers_module;
mod routes;

pub use boot_check_hooks::hooks_fail_the_boot;
pub use class_parts::{
    call, class_declaration, class_method, constant, field, generic, method, parameter,
    python_repr, super_call, undocumented_class,
};
pub use contract_module::{ContractModuleInput, RUNTIME_VERSION, contract_module};
pub use credentials_classes::{CredentialsNames, credentials_class, identity_credentials};
pub use declaration_idioms::{
    frozen_dataclass, frozen_keyword_dataclass, frozen_keyword_dataclass_with_own_repr,
};
pub use input_schemas::{
    INPUT_PARTS, PROOFS_PART, input_schema_id, proof_models, with_input_schemas,
};
pub use matrix_row::{MATRIX_ROW_MISSING, refuse_missing_matrix_row};
pub use module_imports::{ABC_ALIAS, HOOKS_ALIAS, TYPING_ALIAS, module_import};
pub use native_docs_file::{
    FrameworkDocument, NATIVE_DOCS_FILE, native_docs_file, reached_components,
};
pub use number_literal::number_literal;
pub use operation_layout::{OperationTypeNames, OperationTypesLayout, RequestAddition};
pub use operation_types::{OperationTypesInput, operation_types_module};
pub use placement_lines::{
    add_operation_call, credentials_dictionary, credentials_types, operation_types_arguments,
    tuple_literal, unexpected_error_listener,
};
pub use placement_parts::{
    GENERATED_BY_NAME, PLACEMENT_NAME, factory_of, generated_by_statement,
    handler_factories_declaration, hook_factories_parameter, keyword_only_marker, name_expression,
    named_argument, operation_registration, optional_parameter, or_empty_mapping, runtime_call,
    runtime_name, text_expression, typed_parameter, typing_final_declaration,
};
pub use pydantic_forms::refuse_unserved_forms;
pub use pydantic_layout::api_layout;
pub use pydantic_models::{PYDANTIC_MAJOR, PYDANTIC_PACKAGE, RulesMode, pydantic_schemas_module};
pub use python_artefacts::{
    ACCESS_HOOKS_ARTEFACT, BOOT_CHECK_ARTEFACT, BootCheckSwitches, FrameworkRoutesCheck,
    HooksCheck, PYTHON_SERVER_ARTEFACTS, PythonArtefactSwitches, ROUTE_HELPERS_ARTEFACT,
};
pub use python_files::{package_module, printed_module};
pub use python_framework::{
    PythonFramework, PythonFrameworkRow, PythonGenerate, PythonGenerateInput,
    python_server_metadata,
};
pub use python_names::{ApiNames, api_names, member_identifier, part_attributes};
pub use python_options::{
    INDENT_SPACES, PythonOptions, RunTimeDefaults, option_location, parse_python_options,
    read_choice, read_flag, read_rules_option, read_run_time_defaults, refuse_unknown_options,
    refuse_unsupported_option_values,
};
pub use python_server::PythonServer;
pub use redacted_reprs::{REDACTED_CLASS, redacted_marker_class, redacted_reprs};
pub use request_deadline::{deadline_addition, deadline_additions};
pub use route_helpers_module::{
    NAMES_REGISTERED, NAMES_REGISTERED_UNDER_NAMESPACE, route_helpers_module,
};
pub use routes::{RouteEntry, RouteSegment, route_table};
