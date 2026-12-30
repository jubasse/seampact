//! The `axum` target: per api one module of the app, whose types, traits and tables `seampact-family-rust` writes and
//! whose router this crate does.

mod generate;
mod router_module;
mod target;

pub use router_module::{REQUEST_VIEW, router_module};
pub use target::{AXUM, AxumServer};
