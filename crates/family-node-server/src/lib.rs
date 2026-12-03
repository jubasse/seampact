//! The Node server library every server target shares: its options, the route table source and
//! its values, the handler and hook types, the runtime check, the boundary files, the
//! `NodeServer` adapter, and the modules of its thin frameworks, hono and express.

mod access_entries;
mod asked_requirements;
mod boundary_files;
mod error_entries;
mod framework_routes_value;
mod frameworks;
mod handler_forms;
mod handler_map_module;
mod handlers_source;
mod hook_types_source;
mod input_rules_type;
mod link_descriptors;
mod module_imports;
mod namespace_aliases;
mod native_docs_reader;
mod native_docs_runtime_file;
mod node_framework;
mod node_server;
mod operation_entries;
mod operation_forms;
mod options;
mod output_shapes;
mod own_validators_files;
mod param_members;
mod param_rules;
mod plan_entry_values;
pub mod refusal_code;
mod requirement_entries;
mod response_shape;
mod route_entry;
mod route_table;
mod route_table_source;
mod server_runtime_check;
mod server_types;
mod template_writes_slot;
mod type_imports;

pub use access_entries::{
    PrincipalEntry, ValidatorLink, access_entry, credential_source, principal_entry, scope_source,
    signed_source, subject_type, value_source,
};
pub use asked_requirements::{AskedRequirement, RequirementMember, asked_requirements};
pub use boundary_files::{
    BOUNDARY_ARTEFACT, INDEX_ARTEFACT, OWN_VALIDATORS_ARTEFACT, OwnValidators,
    OwnValidatorsOutcome, WrittenOwnValidators, ignored_validators_artefact, module_file,
    native_docs_files, node_server_boundary_files, write_own_validators,
};
pub use error_entries::{error_entry, error_format};
pub use framework_routes_value::framework_routes_value;
pub use frameworks::{EXPRESS, EXPRESS_FRAMEWORK, HONO, HONO_FRAMEWORK};
pub use handler_forms::handler_forms;
pub use handler_map_module::{
    handler_map_declarations, largest_body_limit, response_settings_json,
};
pub use handlers_source::{HandlerParameters, handlers_source};
pub use hook_types_source::hook_types_source;
pub use input_rules_type::{InputRulesTypeSource, input_rules_type_source};
pub use link_descriptors::{types_descriptor_of, validators_descriptor_of};
pub use module_imports::ModuleImports;
pub use native_docs_reader::{DocumentedOperation, NativeDocsContract, read_native_docs_document};
pub use native_docs_runtime_file::{NATIVE_DOCS_RUNTIME_DIRECTORY, native_docs_runtime_file};
pub use node_framework::{
    EntryRefusals, FrameworkArtefacts, FrameworkModuleInput, FrameworkRow, FrameworkSource,
    NODE_SERVER_CONSUMES, NativeDocsPlacement, NativeDocsSource, NodeFramework,
    OwnValidatorsSource, PlacementEntry, node_server_metadata,
};
pub use node_server::{NodeServer, own_validators_library};
pub use operation_entries::{
    concurrency_fix, idempotency_entry, input_entry, version_header_entry,
};
pub use operation_forms::{access_extension_refusals, refuse_operation_forms};
pub use options::{
    AcceptedNodeServerOptions, NodeServerOptions, ResponseSettingsOptions, compression_option_of,
    framework_etag_mode_of, option_value, parse_node_server_options, response_settings_of,
    responses_mode_of,
};
pub use output_shapes::{output_shapes, value_shape};
pub use own_validators_files::{OwnValidatorsLibrary, own_validators_files, planned_or_refused};
pub use param_members::{ParamMember, names_of, object_param_members, params_require_a_member};
pub use param_rules::{list_rule, param_rule, path_param_rule, query_rule, scalar_decoding};
pub use plan_entry_values::{
    paging_entry_value, response_header_value, success_envelope_members, template_value,
};
pub use requirement_entries::requirement_entry;
pub use response_shape::served_response_shape;
pub use route_entry::route_entry;
pub use route_table::{RouteTableOptions, route_table_source};
pub use route_table_source::{SourceExpression, SourceValue, is_slot, json_value, source_of};
pub use server_runtime_check::{
    RuntimeGenerator, RuntimeVerdict, SERVER_RUNTIME_PACKAGE, runtime_verdict,
    server_runtime_refusals,
};
pub use server_types::{
    HANDLERS_MODULE, RequirementName, RequirementParams, denial_type, denial_types,
    handler_access_type, handler_interface_name, import_line, operation_identifier, principal_type,
    requirement_names, unauthenticated_codes,
};
pub use template_writes_slot::template_writes_slot;
pub use type_imports::TypeImports;
