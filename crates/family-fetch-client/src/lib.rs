//! The fetch client library every client target shares: its options, the client module and its
//! runtime, the `client` descriptor, the `FetchClient` adapter, and the axios module.
//!
//! The `fetch` target lives in `seampact-gen-fetch` over [`FetchClient`]; the `axios` target is
//! the [`AXIOS`] instance of this library, a thin framework over the same client.

mod axios_module;
mod client_module;
mod describe;
mod fetch_client;
mod generate;
mod options;
mod plan_json;
pub mod refusal_code;
mod runtime_module;
mod type_namespace;

pub use axios_module::AXIOS;
pub use client_module::RUNTIME_MODULE;
pub use describe::client_method_name;
pub use fetch_client::{FetchClient, fetch_client_metadata};
pub use generate::generate_client;
pub use options::{FetchClientOptions, parse_fetch_client_options};
pub use plan_json::source_json;
pub use runtime_module::runtime_module_source;
pub use type_namespace::type_namespace_name;
