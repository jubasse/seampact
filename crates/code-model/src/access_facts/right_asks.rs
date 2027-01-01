//! How the operations ask a right, and what each ask tells a hook of its subject.

use seampact_ir::{
    ContractIr, Direction, FieldRight, Operation, Param, Requirement, ScopeId, TypeUse,
    ValueSource, ValueSourceIn,
};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::IrLocation;

use super::held_members::{has_holder_member, has_member};
use super::output_rights::{AskedCallers, asked_callers};
use super::presence::{AccessPresence, principal_facts};
use crate::contract_facts::access_identity;
use crate::type_mapping::is_nullable;

/// One ask of a right by an operation.
#[derive(Debug, Clone)]
pub struct RightAsk<'run> {
    /// The operation that asks.
    pub operation: &'run Operation,
    /// Where the id of the resource is read; none when the ask names no subject.
    pub source: Option<&'run ValueSource>,
    /// Whether the ask gives params.
    pub has_params: bool,
    /// The field the right guards, when it guards one.
    pub field_right: Option<&'run FieldRight>,
    /// Where the contract asks.
    pub at: IrLocation,
}

/// The asks of the right `right_id`, by the requirements and the field rights of each operation.
#[must_use]
pub fn right_asks<'run>(ir: &'run ContractIr, right_id: &str) -> Vec<RightAsk<'run>> {
    let mut asks = Vec::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());

        for (index, requirement) in operation.requires.iter().enumerate() {
            if let Requirement::Right(right) = requirement
                && right.right.as_str() == right_id
            {
                asks.push(RightAsk {
                    operation,
                    source: right.subject.as_ref().map(|subject| &subject.source),
                    has_params: right.params.is_some(),
                    field_right: None,
                    at: at.below_index("requires", index),
                });
            }
        }

        for (index, field_right) in operation.field_rights.iter().enumerate() {
            if field_right.right.as_str() == right_id {
                asks.push(field_right_ask(
                    operation,
                    field_right,
                    at.below_index("fieldRights", index),
                ));
            }
        }
    }

    asks
}

/// Whether the hook of a right asked at `asks` always has a caller. A place where nobody is asked says nothing of it,
/// and a member of a reply asked only of a caller with a principal always has one.
#[must_use]
pub fn asked_caller_presence(ir: &ContractIr, asks: &[RightAsk<'_>]) -> AccessPresence {
    AccessPresence::always_if(asks.iter().all(|ask| {
        let has_caller_on_every_request =
            access_identity(ask.operation).is_some_and(|access| !access.optional);

        match ask.field_right {
            Some(field_right) if field_right.direction == Direction::Output => {
                match asked_callers(ir, ask.operation, field_right) {
                    AskedCallers::WithPrincipal | AskedCallers::Nobody => true,
                    AskedCallers::All => has_caller_on_every_request,
                }
            }
            _ => has_caller_on_every_request,
        }
    }))
}

/// Refuses each id of the scope `scope_id` that is not in the path.
pub fn refuse_scope_sources(ir: &ContractIr, scope_id: &str, refusals: &mut Refusals) {
    for (operation_index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(operation_index, operation.id.clone());

        for (index, scope) in operation.scopes.iter().enumerate() {
            if scope.scope.as_str() == scope_id && scope.source.r#in != ValueSourceIn::Path {
                refusals.waiting(
                    "scope.source",
                    &format!("A scope id read from '{}'", scope.source.r#in),
                    &at.below_index("scopes", index).below(&["source"]),
                    Delivery::AfterOneZero,
                );
            }
        }
    }
}

/// Refuses each ask whose subject is not the resolved scope the request holds.
pub fn refuse_other_scopes(scope_id: &ScopeId, asks: &[RightAsk<'_>], refusals: &mut Refusals) {
    for ask in asks {
        let is_resolved_scope = ask.source.is_some_and(|source| {
            source.r#in == ValueSourceIn::Scope && source.name.as_deref() == Some(scope_id.as_str())
        });

        if !is_resolved_scope {
            refusals.waiting(
                "right.subject.source",
                &format!("A right on the scope '{scope_id}' asked of another value"),
                &ask.at.below(&["subject", "source"]),
                Delivery::Consumer,
            );
        }
    }
}

/// Whether each of `asks` has the id of its subject. The caller also reads the principal of the
/// asking operations with [`principal_facts`], which is where an undeclared schema is named.
pub fn subject_presence(
    ir: &ContractIr,
    asks: &[RightAsk<'_>],
    refusals: &mut Refusals,
) -> AccessPresence {
    let mut is_always_there = true;

    for ask in asks {
        is_always_there &= has_subject(ir, ask, refusals);
    }

    AccessPresence::always_if(is_always_there)
}

/// Whether each request that brings `ask` has the id of its subject.
fn has_subject(ir: &ContractIr, ask: &RightAsk<'_>, refusals: &mut Refusals) -> bool {
    let Some(source) = ask.source else {
        return false;
    };
    let operation = ask.operation;
    let name = source.name.as_deref().unwrap_or_default();
    let source_at = ask.at.below(&["subject", "source", "in"]);

    match &source.r#in {
        ValueSourceIn::Path | ValueSourceIn::Scope => true,
        ValueSourceIn::Query => is_required_param(&operation.params.query, name),
        ValueSourceIn::Header => is_required_param(&operation.params.header, name),
        ValueSourceIn::Body => operation.input.as_ref().is_some_and(|input| {
            matches!(&input.schema, TypeUse::Ref(body)
                if !is_nullable(&input.schema) && has_member(ir, body.schema.as_str(), name))
        }),
        ValueSourceIn::Principal => principal_facts(ir, &[operation], refusals, |_, _, _| {})
            .is_some_and(|principal| {
                principal.presence == AccessPresence::Always
                    && principal
                        .schemas
                        .iter()
                        .all(|schema| has_member(ir, schema.as_str(), name))
            }),
        ValueSourceIn::HolderField => ask
            .field_right
            .is_some_and(|field_right| has_holder_member(ir, field_right, name)),
        ValueSourceIn::Host
        | ValueSourceIn::Subdomain
        | ValueSourceIn::Address
        | ValueSourceIn::Resolver => {
            refusals.waiting(
                "right.subject.source",
                &format!("The subject of a right read from '{}'", source.r#in),
                &source_at,
                Delivery::Consumer,
            );

            false
        }
        ValueSourceIn::Unknown(unknown) => {
            refusals.unknown_value(&source_at, unknown.as_str());

            false
        }
    }
}

fn field_right_ask<'run>(
    operation: &'run Operation,
    field_right: &'run FieldRight,
    at: IrLocation,
) -> RightAsk<'run> {
    RightAsk {
        operation,
        source: field_right.subject.as_ref().map(|subject| &subject.source),
        has_params: field_right.params.is_some(),
        field_right: Some(field_right),
        at,
    }
}

fn is_required_param(params: &[Param], name: &str) -> bool {
    params
        .iter()
        .any(|param| param.name == name && param.required)
}
