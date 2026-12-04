//! The `react` target: the queries and hooks of an api for `TanStack` Query, SWR, RTK Query or
//! plain fetch over the fetch client, with the front runtime copied beside them and the api
//! index.
//!
//! The options parser, the plan, the query modules and the `TanStack` hooks module are the front
//! queries library's; this crate holds what is React's: the `"use client"` line, the SWR and RTK
//! Query modules, the plain fetch hooks and the target's registration.

mod fetch_modules;
mod framework;
mod generate;
mod options;
pub mod refusal_code;
mod rtk_api_module;
mod swr_hooks_module;
mod swr_queries_module;
mod tanstack_modules;
mod target;

pub use target::{REACT, ReactTarget};
