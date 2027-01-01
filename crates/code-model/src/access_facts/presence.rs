//! Whether the caller and each resolved scope are there on every operation that reads them.

use indexmap::{IndexMap, IndexSet};
use seampact_ir::{ContractIr, Operation, SchemaId};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::IrLocation;

use crate::contract_facts::{access_identity, principal_schema};

/// Whether a value is there on each operation that reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessPresence {
    /// On each of them.
    Always,
    /// Missing on one of them at least.
    Sometimes,
}

impl AccessPresence {
    /// `Always` for a value nothing lets be missing.
    #[must_use]
    pub const fn always_if(is_always: bool) -> Self {
        if is_always {
            Self::Always
        } else {
            Self::Sometimes
        }
    }
}

/// The caller of some operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrincipalFacts {
    /// Not always there when one of the operations lets a caller without credentials in.
    pub presence: AccessPresence,
    /// The schemas of the principals, in the order first met: a second one has no common type.
    pub schemas: Vec<SchemaId>,
}

/// The caller of `operations`; none when they are all public. `on_new_schema` is given each schema
/// of a principal once, where it is first met, so a language can name its type there.
pub fn principal_facts(
    ir: &ContractIr,
    operations: &[&Operation],
    refusals: &mut Refusals,
    mut on_new_schema: impl FnMut(&SchemaId, &IrLocation, &mut Refusals),
) -> Option<PrincipalFacts> {
    let mut schemas: IndexSet<SchemaId> = IndexSet::new();
    let mut is_always_there = true;
    let mut has_identity = false;

    for operation in operations {
        let Some(access) = access_identity(operation) else {
            is_always_there = false;

            continue;
        };
        let at = IrLocation::root().below(&["identities", access.identity.as_str(), "principal"]);

        has_identity = true;
        is_always_there &= !access.optional;

        let Some(schema) = principal_schema(ir, access.identity) else {
            refusals.waiting(
                "principal.variants",
                "A principal of several variants",
                &at,
                Delivery::AfterOneZero,
            );

            continue;
        };

        if schemas.insert(schema.clone()) {
            on_new_schema(schema, &at.below(&["schema"]), refusals);
        }
    }

    has_identity.then(|| PrincipalFacts {
        presence: AccessPresence::always_if(is_always_there),
        schemas: schemas.into_iter().collect(),
    })
}

/// Refuses the right or rule `id`, of the `kind` given, asked by callers of different principals:
/// its hook has no one type for them.
pub fn refuse_several_principals(
    schemas: &[SchemaId],
    kind: &str,
    id: &str,
    at: &IrLocation,
    refusals: &mut Refusals,
) {
    if schemas.len() > 1 {
        refusals.waiting(
            &format!("{kind}.principals"),
            &format!("The {kind} '{id}', which callers of different principals ask,"),
            at,
            Delivery::Consumer,
        );
    }
}

/// The scopes `operation` resolves, in its order.
#[must_use]
pub fn scope_ids(operation: &Operation) -> Vec<&str> {
    operation
        .scopes
        .iter()
        .map(|scope| scope.scope.as_str())
        .collect()
}

/// Each scope of `resolved`, a list per operation, in the order first met.
#[must_use]
pub fn scope_presences<'ids>(resolved: &[Vec<&'ids str>]) -> IndexMap<&'ids str, AccessPresence> {
    let mut uses: IndexMap<&str, usize> = IndexMap::new();

    for scope_id in resolved.iter().flatten() {
        *uses.entry(scope_id).or_default() += 1;
    }

    uses.into_iter()
        .map(|(scope_id, count)| (scope_id, AccessPresence::always_if(count == resolved.len())))
        .collect()
}
