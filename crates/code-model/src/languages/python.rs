//! The Python rules, as the 1.x `printer.py` writes them for ruff, and the literal printing
//! only Python has.

mod python_data;
mod python_imports;
mod rules;
mod stdlib_modules;

pub(crate) use python_data::python_data_text;
pub use python_data::python_float_text;
pub use python_imports::{python_import_groups, python_local_imports};
pub use rules::PYTHON;
