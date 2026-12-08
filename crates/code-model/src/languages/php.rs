//! The PHP rules, type mapping and the parts only PHP has: its types, its builder idioms and its
//! float text.

mod php_float;
mod php_syntax;
mod php_types;
mod rules;

pub(crate) use php_float::php_float_text;
pub use php_syntax::{
    call_on, class_constant, dumped, exported, function_call, index_of, instance, member_of,
    named_argument, static_call, static_member, variable,
};
pub use php_types::{php_doc_type, php_param_doc_line, php_param_type, php_property_type};
pub use rules::{PHP, PHP_TYPES};
