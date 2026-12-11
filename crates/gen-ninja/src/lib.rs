//! The `ninja` target: per api one package holding `schemas.py`, `operations.py`, `contract.py`,
//! `routes.py` (unless `routeHelpers` is off), `django.py` (the boundary middleware's
//! declaration), `ninja.py` (the placement and `bind_<api>()`) and, with `nativeDocs`,
//! `native_docs.json`.
//!
//! `options` reads what the entry asks, `generate` writes the files and `placement_module` prints
//! the placement through the code model.

mod generate;
mod options;
mod placement_module;
mod target;
mod views_mode;

pub use target::{NINJA, NINJA_FRAMEWORK};
