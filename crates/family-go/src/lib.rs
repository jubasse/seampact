//! The Go server library the echo and gin targets share: the names of an api's package, its types,
//! and the layout of the source it writes.

mod aligned_rows;
mod doc_comment;
mod go_file;
mod go_literal;
mod go_names;
mod go_types;
mod go_value;
mod go_writer;
mod name_scope;
mod redaction;
mod schemas_module;

pub use doc_comment::{declaration_comment, doc_comment};
pub use go_file::{GoImports, go_file};
pub use go_literal::{string_literal, struct_tag};
pub use go_names::{GoNames, go_names};
pub use go_types::{GoTypes, RUNTIME_PACKAGE};
pub use go_value::{keyed_value, one_line_value, one_per_line};
pub use go_writer::{GoConstant, GoField, GoWriter};
pub use schemas_module::schemas_module;
