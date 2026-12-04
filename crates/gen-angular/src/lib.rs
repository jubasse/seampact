//! The `angular` target: an `HttpClient` service over the fetch client with plain fetch readers
//! built on Angular's `resource()`, and `NgRx` or `NgRx Signals` state fed from the same plan.
//!
//! The options parser, the plan, the plain fetch queries module and the runtime live in
//! `seampact-family-front-queries`; this crate holds what is Angular's: the service, the
//! `HttpClient` fetch, the `NgRx` actions and effects, and the Signal Store features.

mod angular_framework;
mod fetch;
mod generate;
mod ngrx;
mod ngrx_signals;
mod options;
pub mod refusal_code;
mod target;

pub use options::{AngularQueryOptions, StateLibrary};
pub use target::{ANGULAR, AngularTarget};
