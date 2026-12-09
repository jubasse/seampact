//! The rules of each language the code model prints.

mod java;
mod php;
mod python;

pub use java::JAVA;
pub(crate) use php::php_float_text;
pub use php::{
    PHP, PHP_TYPES, call_on, class_constant, dumped, exported, function_call, index_of, instance,
    member_of, named_argument, php_doc_type, php_param_doc_line, php_param_type, php_property_type,
    static_call, static_member, variable,
};
pub use python::PYTHON;
pub(crate) use python::python_data_text;
