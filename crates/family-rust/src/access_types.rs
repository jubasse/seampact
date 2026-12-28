//! The types of the caller and of the resolved scopes, as the hooks and the handlers of an api receive them.

use indexmap::IndexMap;
use seampact_code_model::{access_identity, principal_schema};
use seampact_ir::{ContractIr, Operation, SchemaId};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::IrLocation;

use crate::rust_names::{RustNames, ScopeValueNames};
use crate::rust_types::{RustTypes, TEXT};

/// Whether a value is there on each operation that reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    Always,
    Sometimes,
}

impl Presence {
    pub(crate) const fn always_if(is_always: bool) -> Self {
        if is_always {
            Self::Always
        } else {
            Self::Sometimes
        }
    }

    /// `type_text`, an `Option` for a value that may be missing.
    pub(crate) fn wrap(self, type_text: String) -> String {
        match self {
            Self::Always => type_text,
            Self::Sometimes => format!("Option<{type_text}>"),
        }
    }
}

/// The caller of some operations.
pub(crate) struct PrincipalType {
    pub(crate) type_text: String,
    /// Not always there when one of the operations lets a caller without credentials in.
    pub(crate) presence: Presence,
    /// The schemas of the principals: a second one has no common type.
    pub(crate) schemas: Vec<SchemaId>,
}

/// A scope some operations resolve.
pub(crate) struct ScopeUse<'run> {
    pub(crate) names: &'run ScopeValueNames,
    pub(crate) presence: Presence,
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
        let mut type_by_schema: IndexMap<SchemaId, String> = IndexMap::new();
        let mut is_always_there = true;
        let mut has_identity = false;

        for operation in operations {
            let Some(access) = access_identity(operation) else {
                is_always_there = false;

                continue;
            };
            let at =
                IrLocation::root().below(&["identities", access.identity.as_str(), "principal"]);

            has_identity = true;
            is_always_there &= !access.optional;

            let Some(schema) = principal_schema(self.ir, access.identity) else {
                refusals.waiting(
                    "principal.variants",
                    "A principal of several variants",
                    &at,
                    Delivery::AfterOneZero,
                );

                continue;
            };

            if !type_by_schema.contains_key(schema) {
                let type_text =
                    self.types
                        .schema_type(schema.as_str(), &at.below(&["schema"]), refusals);

                type_by_schema.insert(schema.clone(), type_text);
            }
        }

        has_identity.then(|| PrincipalType {
            type_text: type_by_schema
                .values()
                .next()
                .cloned()
                .unwrap_or_else(|| TEXT.to_owned()),
            presence: Presence::always_if(is_always_there),
            schemas: type_by_schema.into_keys().collect(),
        })
    }

    /// The scopes in `resolved`, a list per operation, in the order first met.
    pub(crate) fn scopes(self, resolved: &[Vec<&str>]) -> Vec<ScopeUse<'run>> {
        let mut uses: IndexMap<&str, usize> = IndexMap::new();

        for scope_id in resolved.iter().flatten() {
            *uses.entry(scope_id).or_default() += 1;
        }

        uses.into_iter()
            .filter_map(|(scope_id, count)| {
                // A name `RustNames` lacks was refused there.
                let names = self.names.hooks.scope_values.get(scope_id)?;

                Some(ScopeUse {
                    names,
                    presence: Presence::always_if(count == resolved.len()),
                })
            })
            .collect()
    }
}

/// The scopes `operation` resolves, in its order.
pub(crate) fn scope_ids(operation: &Operation) -> Vec<&str> {
    operation
        .scopes
        .iter()
        .map(|scope| scope.scope.as_str())
        .collect()
}
