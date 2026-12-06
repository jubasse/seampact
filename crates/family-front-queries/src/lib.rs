//! The front queries library every front target shares: the options parser, the refusal of a
//! client the queries are not generated over yet, the operation sources, the `TanStack Query` and
//! plain fetch queries modules, the `TanStack` hooks module, the copied front runtime, and the
//! `FrontFramework` row, the `QueryLibraries` of a framework and the `FrontTarget` adapter a
//! registry entry is.

mod client_error_style;
mod fetch_mode_sources;
mod fetch_queries_module;
mod front_framework;
mod front_modules;
mod front_runtime_file;
mod front_target;
mod operation_sources;
mod query_libraries;
mod query_options;
pub mod refusal_code;
mod tanstack_hooks_module;
mod tanstack_queries_module;

pub use client_error_style::refuse_unsupported_client_error_style;
pub use fetch_mode_sources::{
    AS_ERROR_SOURCE, MUTATE_OUTCOME_TYPE, ReactiveCells, caller_options_parameter,
    cells_mutation_source, is_retryable_source, mutation_caller_options_source, retry_check_source,
};
pub use fetch_queries_module::{FetchQueriesOptions, fetch_queries_module_source};
pub use front_framework::{FrontFramework, ITEMS_OF, QUERIES_ARTEFACT};
pub use front_modules::{
    FrontImports, FrontModuleSources, UnitsImports, front_module_files, front_module_imports,
    plan_front_queries, refuse_items_of_without_infinite, runtime_indexed_module,
};
pub use front_runtime_file::{
    FRONT_MODULE_SUFFIX, FRONT_RUNTIME_MODULE, FRONT_RUNTIME_SPECIFIER, FRONT_RUNTIME_TYPE_NAMES,
    front_runtime_file,
};
pub use front_target::{FrontInput, FrontRow, FrontTarget, front_target_metadata};
pub use operation_sources::{
    CONTRACT_ERROR_GUARD, ErrorMember, METHOD_RESULT_TYPE, PlanForms, QueriesImports,
    REQUIRED_CALL_TYPE, constant_case, constant_case_of, factory_options_parameter,
    keys_object_source, next_page_constant_name, next_page_constants, operation_type,
    operation_types_source, plan_forms, resource_type_source, resource_union, result_expression,
    settings_type_source, stale_time_member,
};
pub use query_libraries::QueryLibraries;
pub use query_options::{
    FrontQueryOptions, FrontQueryOptionsSpec, SwitchSettings, parse_front_query_options,
    refuse_no_pairs,
};
pub use tanstack_hooks_module::{TanstackHooks, tanstack_hooks_module_source};
pub use tanstack_queries_module::{
    TanstackAdapter, TanstackQueriesOptions, tanstack_queries_module_source,
};
