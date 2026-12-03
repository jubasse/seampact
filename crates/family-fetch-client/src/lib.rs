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

pub use axios_module::{AXIOS, AXIOS_MODULE, axios_module_source, generate_axios_client};
pub use client_module::{
    CLIENT_MODULE, ClientOperation, INDEX_MODULE, MODULE_EXTENSION, RUNTIME_MODULE,
    client_module_source,
};
pub use describe::{client_method_name, describe_client};
pub use fetch_client::{FetchClient, GenerateClientFiles, fetch_client_metadata};
pub use generate::{CLIENT_ARTEFACT, generate_client};
pub use options::{FetchClientOptions, parse_fetch_client_options};
pub use plan_json::{source_json, texts};
pub use runtime_module::runtime_module_source;
pub use type_namespace::type_namespace_name;
