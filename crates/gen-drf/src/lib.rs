//! The `drf` target: per api one package holding `schemas.py`, `operations.py`, `contract.py`,
//! `routes.py` (unless `routeHelpers` is off), `urls.py`, `settings.py`, `django.py` (the
//! boundary middleware's declaration) and `drf.py` (the serializers and views).
//!
//! `options` reads what the entry asks, `generate` writes the files; `dataclass_schemas`,
//! `operation_types` and `drf_module` print the three modules the target owns.

mod api_layout;
mod dataclass_schemas;
mod drf_module;
mod generate;
mod module_parts;
mod operation_types;
mod options;
mod python_types;
mod serializer_fields;
mod target;

pub use target::{DRF, DRF_FRAMEWORK};
