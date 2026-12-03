//! The `msw` target: a mocks module of Mock Service Worker 2 handlers, one set per operation,
//! its runtime copied beside it and the api index.
//!
//! The handlers answer what the fetch client reads, from the same plan, so a mock answers only
//! what the client can read; a form the client refuses or the mock cannot write is refused by name.

mod error_writings;
mod generate;
mod mock_path;
mod mock_plan;
mod mock_plan_json;
mod mocks_module;
mod options;
pub mod refusal_code;
mod runtime_module;
mod success_writing;
mod target;

pub use target::{MSW, MswTarget};
