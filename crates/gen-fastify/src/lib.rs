//! The `fastify` target: the `fastify` module of each api, the plugin built from its route table
//! over the Fastify placement of the Node server runtime, its own Ajv validators, and the docs
//! module for `@fastify/swagger`.

mod ajv;
mod fastify_docs_module;
mod fastify_module;
mod target;

pub use target::{FASTIFY, FASTIFY_FRAMEWORK};
