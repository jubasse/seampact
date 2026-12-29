//! The steps the seampact axum target runs between axum and an app's handlers.
//!
//! The router `seampact generate` writes calls this crate, and [`seampact_runtime`] for every step that knows no
//! framework. No step here needs an `axum::Router`, so an app that cannot merge the generated one can call them from
//! its own.

mod panic;
mod reply;
mod request;

pub use panic::catch_panic;
pub use reply::{into_response, respond};
pub use request::{open_request, read_body, request_headers};

/// This crate's version. The boot check compares it with the version of the generator that wrote the app's code.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
