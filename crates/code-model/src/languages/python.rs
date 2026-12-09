//! The Python rules, as the 1.x `printer.py` writes them for ruff, and the literal printing
//! only Python has.

mod python_data;
mod rules;

pub(crate) use python_data::python_data_text;
pub use rules::PYTHON;
