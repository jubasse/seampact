//! The steps the seampact axum target runs between axum and an app's handlers.
//!
//! The router `seampact generate` writes calls this crate, and [`seampact_runtime`] for every step that knows no
//! framework. No step here needs an `axum::Router`, so an app that cannot merge the generated one can call them from
//! its own.

mod hook_request;
mod not_served;
mod options;
mod panic;
mod reply;
mod request;
mod store_spawner;

pub use hook_request::HookRequest;
pub use not_served::{method_router, not_served};
pub use options::Options;
pub use panic::catch_panic;
pub use reply::{into_response, respond};
pub use request::{read_request, request_headers};
/// What a generated router returns when its api cannot start.
pub use seampact_runtime::BootError;
pub use store_spawner::store_spawner;

/// This crate's version. The boot check compares it with the version of the generator that wrote the app's code.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
