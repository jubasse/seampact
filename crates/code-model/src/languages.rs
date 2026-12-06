//! The rules of each language the code model prints.

mod java;
mod php;
mod python;

pub use java::JAVA;
pub use php::{PHP, PHP_TYPES};
pub use python::PYTHON;
