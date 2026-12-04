//! The `vue` target: composables over `TanStack Query`, Pinia Colada or plain fetch, built on the
//! query plan and the fetch client the front targets share.
//!
//! The options parser, the plan, the `TanStack` queries module, the plain fetch queries module and
//! the runtime live in `seampact-family-front-queries`; this crate holds what is Vue's: its
//! composables, its Pinia Colada queries and its plain fetch composables.

mod composable_options_parameters;
mod fetch;
mod generate;
mod options;
mod pinia_colada;
mod tanstack;
mod target;
mod vue_framework;

pub use options::{QueryLibrary, VueQueryOptions};
pub use target::{VUE, VueTarget};
