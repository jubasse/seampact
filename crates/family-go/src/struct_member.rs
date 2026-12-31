//! A struct of the package of an api, with the methods that hide what is secret in it.

use seampact_ir::TypeUse;

use crate::go_file::GoImports;
use crate::go_writer::{GoField, GoWriter};
use crate::redaction::{MemberDisplay, PrintedMember, SensitiveSchemas, write_redacted_methods};

/// A field of a struct of the package, as the struct prints it.
pub(crate) struct StructMember {
    pub(crate) field: GoField,
    pub(crate) printed: PrintedMember,
    pub(crate) leads_to_a_secret: bool,
}

impl StructMember {
    pub(crate) fn new(name: &str, type_text: String, display: MemberDisplay) -> Self {
        Self {
            field: GoField {
                comment: Vec::new(),
                name: Some(name.to_owned()),
                type_text,
                tag: None,
            },
            printed: PrintedMember {
                field: name.to_owned(),
                log_key: name.to_lowercase(),
                display,
            },
            leads_to_a_secret: display != MemberDisplay::Value,
        }
    }

    /// A member that holds a value of `type_use`, as the Go type `type_text`.
    pub(crate) fn holding(
        name: &str,
        type_text: String,
        type_use: &TypeUse,
        sensitive: &SensitiveSchemas<'_>,
    ) -> Self {
        let display = sensitive.display_of_use(type_use, &type_text);

        Self {
            leads_to_a_secret: sensitive.is_reached_by(type_use),
            ..Self::new(name, type_text, display)
        }
    }
}

/// Writes the struct `type_name`, with the methods that hide what is secret in it.
pub(crate) fn write_struct(
    writer: &mut GoWriter,
    imports: &mut GoImports,
    type_name: &str,
    comment: &[String],
    members: Vec<StructMember>,
) {
    let is_redacted = members.iter().any(|member| member.leads_to_a_secret);
    let (fields, printed): (Vec<GoField>, Vec<PrintedMember>) = members
        .into_iter()
        .map(|member| (member.field, member.printed))
        .unzip();

    writer.blank_line();
    writer.lines(comment);
    writer.structure(type_name, &fields);

    if is_redacted {
        write_redacted_methods(writer, imports, type_name, None, &printed);
    }
}
