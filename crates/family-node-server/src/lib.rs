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
mod sibling_imports;
mod template_writes_slot;
#[cfg(test)]
mod test_support;
mod type_imports;

pub use boundary_files::OwnValidators;
pub use frameworks::{EXPRESS, HONO};
pub use handler_map_module::{
    handler_map_declarations, largest_body_limit, response_settings_json,
};
pub use handlers_source::HandlerParameters;
pub use native_docs_reader::NativeDocsContract;
pub use node_framework::{
    FrameworkArtefacts, FrameworkModuleInput, FrameworkRow, NODE_SERVER_CONSUMES,
    NativeDocsPlacement, NodeFramework, PlacementEntry, node_server_metadata,
};
pub use node_server::NodeServer;
pub use options::{AcceptedNodeServerOptions, NodeServerOptions, response_settings_of};
pub use own_validators_files::{OwnValidatorsLibrary, own_validators_files, planned_or_refused};
pub use server_runtime_check::SERVER_RUNTIME_PACKAGE;
pub use server_types::handler_interface_name;
pub use sibling_imports::{contract_document_import, handlers_import, hooks_and_routes_imports};
