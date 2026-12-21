//! The include request parameter (`format.include`, ADR 0002 section 7): an optional list of the
//! relationship names of the operation's resource, derived on a safe operation whose success
//! payload is the resource's item or a page of it, under a format that declares the include role
//! and whose rendered shape writes relationship slots. A relay route derives it when the operation
//! it relays has it.

use seampact_ir::{
    ArrayTypeUse, DerivedFrom, Direction, IncludeRole, IncludeStyle, OperationInclude, QueryStyle,
    QueryWire, QueryWireKind, Relationship, ResponseShape, TypeUse, WireFormat, derivation_ids,
};
use seampact_pass_tree_nodes::tree_nodes_renders_relationships;
use seampact_pass_tree_shared::tree_nodes_resource_node;
use seampact_pipeline::{DraftOperation, PassError};

use crate::paging::one_of_use;
use crate::params::{DeriveWireDerived, DeriveWireParamPlace, derive_wire_add_param};
use crate::relayed::derive_wire_relayed_of;
use crate::routes::{DeriveWireRoute, DeriveWireScope};

/// Writes the include parameter and the operation's `include` member when the operation renders
/// relationships.
///
/// # Errors
///
/// An internal error for a relay route that lacks the resource or the format it copies.
pub(crate) fn derive_wire_include(
    route: &DeriveWireRoute,
    scope: &mut DeriveWireScope<'_, '_, '_>,
) -> Result<(), PassError> {
    let operation = scope.operation_of(route.operation)?;
    let Some(relationships) = relationships_of(operation) else {
        return Ok(());
    };
    let Some(format) = operation
        .format
        .as_ref()
        .and_then(|id| scope.draft.formats.get(id))
    else {
        return Ok(());
    };
    let Some(role) = format
        .request
        .as_ref()
        .and_then(|request| request.include.as_ref())
    else {
        return Ok(());
    };

    if !renders_relationships(route, operation, format, scope)? {
        return Ok(());
    }

    let derived_from = DerivedFrom {
        derivation: derivation_ids::FORMAT_INCLUDE,
        from: std::iter::once(format.origin.clone())
            .chain(
                relationships
                    .iter()
                    .map(|relationship| relationship.origin.clone()),
            )
            .collect(),
    };
    let names: Vec<&str> = relationships
        .iter()
        .map(|relationship| relationship.name.as_str())
        .collect();
    let derived = DeriveWireDerived {
        name: role.name.clone(),
        r#type: TypeUse::Array(ArrayTypeUse {
            items: Box::new(TypeUse::Scalar(one_of_use(&names)?)),
            min_items: None,
            max_items: None,
            nullable: None,
            docs: None,
            examples: None,
        }),
        required: false,
        derived_from: derived_from.clone(),
        wire: Some(include_wire(role)),
    };

    derive_wire_add_param(route, DeriveWireParamPlace::Query, derived, scope)?;
    scope.output_of(route.operation)?.include = Some(OperationInclude {
        param: role.name.clone(),
        derived_from,
    });

    Ok(())
}

fn relationships_of(operation: &DraftOperation) -> Option<&[Relationship]> {
    operation
        .resource
        .as_ref()
        .and_then(|resource| resource.relationships.as_deref())
        .filter(|relationships| !relationships.is_empty())
}

fn include_wire(role: &IncludeRole) -> QueryWire {
    QueryWire {
        kind: QueryWireKind::List,
        style: QueryStyle::Form,
        explode: role.style == IncludeStyle::Repeat,
        brackets: false,
    }
}

// A relay route renders what the route it relays renders; any other operation must be safe and answer
// its resource's item, alone or paged, through a body that writes relationship slots.
fn renders_relationships(
    route: &DeriveWireRoute,
    operation: &DraftOperation,
    format: &WireFormat,
    scope: &DeriveWireScope<'_, '_, '_>,
) -> Result<bool, PassError> {
    if operation.relays.is_some() {
        let relayed = derive_wire_relayed_of(route, scope)?;

        return Ok(relayed.is_some_and(|relayed| relayed.operation.has_include()));
    }

    if operation.safe != Some(true) {
        return Ok(false);
    }

    let nodes = scope.context.inherited.nodes();
    let Some(resource) = tree_nodes_resource_node(nodes, scope.node_of(route)?)? else {
        return Ok(false);
    };
    let item_pointer = format!("{}/item", resource.node.pointer);
    let Some(item) = scope.schemas.type_use(&item_pointer, Direction::Output)? else {
        return Ok(false);
    };
    let style = operation
        .paging
        .as_ref()
        .and_then(|paging| paging.style.as_ref())
        .and_then(|id| scope.draft.pagings.get(id));

    for response in scope.responses_of(route.operation)? {
        let answers_item = matches!(response.shape, ResponseShape::Item | ResponseShape::Page)
            && response.body.as_ref() == Some(&item);

        if answers_item && tree_nodes_renders_relationships(format, &response.shape, style)? {
            return Ok(true);
        }
    }

    Ok(false)
}
