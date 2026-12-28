//! The text of a generated struct, whose `Debug` never shows a sensitive value.

use seampact_plan::server_forms::REDACTED;

use crate::rust_writer::{RustWriter, string_literal};

/// The `derive` line of a struct.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StructDerives {
    /// With `Debug`.
    pub(crate) plain: &'static str,
    /// Without it: the `Debug` of a struct that holds a sensitive value is written.
    pub(crate) redacted: &'static str,
}

/// A field of a generated struct.
pub(crate) struct StructField<'run> {
    pub(crate) doc: Vec<String>,
    pub(crate) name: &'run str,
    pub(crate) type_text: String,
    pub(crate) attributes: Vec<String>,
    pub(crate) is_sensitive: bool,
}

/// Writes the public struct `type_name`, under the doc comment its caller wrote.
pub(crate) fn write_struct(
    writer: &mut RustWriter,
    derives: StructDerives,
    type_name: &str,
    fields: &[StructField<'_>],
) {
    let is_redacted = fields.iter().any(|field| field.is_sensitive);

    writer.line(if is_redacted {
        derives.redacted
    } else {
        derives.plain
    });
    writer.block(&format!("pub struct {type_name}"), |body| {
        for field in fields {
            body.lines(&field.doc);
            body.attribute("serde", &field.attributes);
            body.field(field.name, &field.type_text);
        }
    });

    if is_redacted {
        redacted_debug(writer, type_name, fields);
    }
}

/// The `Debug` of a struct that prints its sensitive fields as `[redacted]`.
fn redacted_debug(writer: &mut RustWriter, type_name: &str, fields: &[StructField<'_>]) {
    let signature =
        "fn fmt(&self, formatter: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result";

    writer.blank_line();
    writer.block(&format!("impl ::std::fmt::Debug for {type_name}"), |body| {
        body.block(signature, |method| {
            method.line("formatter");
            method.indented(|chain| {
                chain.call(".debug_struct(", &[string_literal(type_name)], ")");

                for field in fields {
                    let value = if field.is_sensitive {
                        format!("&format_args!({})", string_literal(REDACTED))
                    } else {
                        format!("&self.{}", field.name)
                    };

                    chain.call(".field(", &[string_literal(field.name), value], ")");
                }

                chain.line(".finish()");
            });
        });
    });
}
