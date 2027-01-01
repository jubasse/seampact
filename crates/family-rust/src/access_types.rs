//! The types of the caller and of the resolved scopes, as the hooks and the handlers of an api receive them.

use seampact_code_model::{AccessPresence, principal_facts, scope_presences};
use seampact_ir::{ContractIr, Operation, SchemaId};
use seampact_plan::server_forms::Refusals;

use crate::rust_names::{RustNames, ScopeValueNames};
use crate::rust_types::{RustTypes, TEXT};
use crate::rust_writer::RustWriter;

/// `type_text`, an `Option` for a value that may be missing.
pub(crate) fn optional_unless_always(presence: AccessPresence, type_text: String) -> String {
    match presence {
        AccessPresence::Always => type_text,
        AccessPresence::Sometimes => format!("Option<{type_text}>"),
    }
}

/// The caller of some operations.
pub(crate) struct PrincipalType {
    pub(crate) type_text: String,
    /// Not always there when one of the operations lets a caller without credentials in.
    pub(crate) presence: AccessPresence,
    /// The schemas of the principals: a second one has no common type.
    pub(crate) schemas: Vec<SchemaId>,
}

/// A scope some operations resolve.
pub(crate) struct ScopeUse<'run> {
    pub(crate) names: &'run ScopeValueNames,
    pub(crate) presence: AccessPresence,
}

/// Writes the associated type `type_name` of a trait of the app: its value of the scope `id`.
///
/// Its bound is the same for every contract, so that a right added to one never breaks the app.
pub(crate) fn write_scope_type(body: &mut RustWriter, id: &str, type_name: &str) {
    body.line(&format!("/// The app's value of the scope `{id}`."));
    body.line("///");
    body.line("/// The boundary may copy it: put a heavy value in an `Arc`.");

    let on_one_line = format!("type {type_name}: Clone + Send + Sync + 'static");

    // rustfmt does not count the semicolon.
    if body.fits(&on_one_line) {
        body.line(&format!("{on_one_line};"));

        return;
    }

    body.line(&format!("type {type_name}: Clone"));
    body.indented(|bounds| {
        for bound in ["+ Send", "+ Sync", "+ 'static;"] {
            bounds.line(bound);
        }
    });
}

#[derive(Clone, Copy)]
pub(crate) struct AccessTypes<'run> {
    ir: &'run ContractIr,
    names: &'run RustNames,
    types: RustTypes<'run>,
}

impl<'run> AccessTypes<'run> {
    pub(crate) const fn new(ir: &'run ContractIr, names: &'run RustNames) -> Self {
        Self {
            ir,
            names,
            types: RustTypes::beside_schemas(ir, names),
        }
    }

    /// The caller of `operations`; none when they are all public.
    pub(crate) fn principal(
        self,
        operations: &[&Operation],
        refusals: &mut Refusals,
    ) -> Option<PrincipalType> {
        let mut type_texts: Vec<String> = Vec::new();
        let facts = principal_facts(self.ir, operations, refusals, |schema, at, refusals| {
            type_texts.push(self.types.schema_type(schema.as_str(), at, refusals));
        })?;

        Some(PrincipalType {
            type_text: type_texts
                .into_iter()
                .next()
                .unwrap_or_else(|| TEXT.to_owned()),
            presence: facts.presence,
            schemas: facts.schemas,
        })
    }

    /// The scopes in `resolved`, a list per operation, in the order first met.
    pub(crate) fn scopes(self, resolved: &[Vec<&str>]) -> Vec<ScopeUse<'run>> {
        scope_presences(resolved)
            .into_iter()
            .filter_map(|(scope_id, presence)| {
                // A name `RustNames` lacks was refused there.
                let names = self.names.hooks.scope_values.get(scope_id)?;

                Some(ScopeUse { names, presence })
            })
            .collect()
    }
}
