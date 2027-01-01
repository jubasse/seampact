//! The language-neutral half of every generator family.
//!
//! A family calls these functions from its own `generate`, where its TypeScript calls the
//! library function, and merges their refusals as its TypeScript does.

pub mod bodies;
mod boundary_answers;
pub mod client;
mod client_filled_headers;
mod collected;
mod guest_field_rights;
pub mod headers;
mod inconsistent_ir;
mod mounted_base_paths;
mod not_generated_forms;
pub mod paging;
pub mod queries;
mod query_list_wire;
pub mod refusal_code;
pub mod routes;
mod schema_direction;
pub mod server_forms;
pub mod target_options;
mod type_script_identifier;
pub mod validators;

pub use boundary_answers::{JSON_MEDIA_TYPE, is_answered_by_boundary};
pub(crate) use client_filled_headers::{
    ClientFilledHeaders, FilledIdempotency, client_filled_headers_of,
};
pub use collected::{Collected, refusal_gate};
pub use guest_field_rights::{is_guest_field_right, mark_guest_field_rights};
pub use inconsistent_ir::{
    refuse_duplicate_headers, refuse_page_without_paging_style, refuse_response_without_body,
    refuse_undeclared_enum, refuse_undeclared_error_code, refuse_undeclared_schema,
};
pub use mounted_base_paths::mounted_base_paths;
pub use not_generated_forms::{
    refuse_brackets_query_list, refuse_query_wire, refuse_response_shape,
};
pub use query_list_wire::{QueryListWire, query_list_wire_of};
pub use schema_direction::SchemaDirection;
pub use type_script_identifier::{internal_naming_error, type_script_identifier};
