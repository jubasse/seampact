//! The context of each operation: the caller and the resolved scopes, as its handler receives them.

use seampact_code_model::scope_ids;
use seampact_ir::Operation;

use super::OperationsModule;
use crate::access_types::optional_unless_always;
use crate::rust_names::OperationOutcomeNames;
use crate::rust_writer::RustWriter;

impl OperationsModule<'_> {
    /// The struct of the context of `operation`, empty for a public operation without a scope.
    ///
    /// It derives nothing: a `Debug` would print the principal.
    pub(super) fn context(&mut self, operation: &Operation, outcome: &OperationOutcomeNames) {
        let principal = self.access.principal(&[operation], self.refusals);
        let scopes = self.access.scopes(&[scope_ids(operation)]);
        let mut fields = Vec::with_capacity(scopes.len() + 1);

        if let Some(principal) = principal {
            fields.push((
                "Who calls.",
                "principal",
                optional_unless_always(principal.presence, principal.type_text),
            ));
        }

        let mut parameters = Vec::with_capacity(scopes.len());

        for scope in scopes {
            let value = &scope.names.type_name;

            fields.push((
                "The app's value of the scope.",
                scope.names.field.as_str(),
                optional_unless_always(scope.presence, value.clone()),
            ));
            parameters.push(value.clone());
        }

        let head = format!("pub struct {}", outcome.context);

        self.writer.blank_line();
        self.writer.line(&format!(
            "/// What the boundary established about a call of `{}`.",
            operation.id.as_str()
        ));

        if parameters.is_empty() {
            self.writer.block(&head, |body| write_fields(body, &fields));
        } else {
            self.writer
                .generic_block(&head, &parameters, |body| write_fields(body, &fields));
        }
    }
}

fn write_fields(writer: &mut RustWriter, fields: &[(&str, &str, String)]) {
    for (comment, name, type_text) in fields {
        writer.line(&format!("/// {comment}"));
        writer.field(name, type_text);
    }
}
