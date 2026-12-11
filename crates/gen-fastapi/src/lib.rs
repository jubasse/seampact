//! The `fastapi` target: per api one package holding `schemas.py`, `operations.py`, `contract.py`,
//! `routes.py` (the route names and URL builders, unless `routeHelpers` is off), `fastapi.py` (the
//! placement and `bind_<api>()`) and, with `nativeDocs`, `native_docs.json`.
//!
//! `options` reads what the entry asks, `generate` writes the files and `placement_module` prints
//! the placement through the code model.

mod generate;
mod options;
mod placement_module;
mod target;

pub use target::{FASTAPI, FASTAPI_FRAMEWORK};
