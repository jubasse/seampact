//! The Go server library the echo and gin targets share: the names of an api's package, its types,
//! and the layout of the source it writes.

mod aligned_rows;
mod doc_comment;
mod go_file;
mod go_literal;
mod go_value;
mod go_writer;

pub use doc_comment::{declaration_comment, doc_comment};
pub use go_file::{GoImports, go_file};
pub use go_literal::{string_literal, struct_tag};
pub use go_value::{keyed_value, one_line_value, one_per_line};
pub use go_writer::{GoConstant, GoField, GoWriter};
