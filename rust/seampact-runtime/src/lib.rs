//! The framework-neutral steps the seampact Rust server targets run around an app's handlers.
//!
//! The code `seampact generate` writes into an app calls this crate, through the adapter crate of
//! its framework. Every step is synchronous and names no framework.

mod canonical_json;
mod digest;

pub use digest::{IdempotencyKeyParts, idempotency_key, strong_etag, throttle_key};
