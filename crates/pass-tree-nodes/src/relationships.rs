//! The relationships of collections and singles (grammar section 6): each target resolved to one
//! collection and each field checked against the item, then written on the resource of every
//! operation of the node.

use std::collections::HashMap;

use seampact_diagnostics::RelatedLocation;
use seampact_ir::{
    Direction, HttpMethod, OpShorthand, Origin, Relationship, RelationshipTarget, TypeUse,
};
use seampact_js::cmp_utf16;
use seampact_json::JsonValue;
use seampact_pass_tree_shared::{
    tree_nodes_answered_use, tree_nodes_id_param, tree_nodes_object_of, tree_nodes_text,
};
use seampact_pipeline::{
    DraftOperation, PassError, TreeNode, TreeNodeId, TreeNodeKind, TreeNodes, pointer_below,
};

use crate::diagnostics::{
    TreeNodesDiagnosticOptions, TreeNodesRule, tree_nodes_error, tree_nodes_node_origin,
};
use crate::pass::TreeNodesScope;
use crate::relays::tree_nodes_relayed_route;

/// What a relationship says where it is written.
struct Written<'raw> {
    name: &'raw str,
    collection: &'raw str,
    many: bool,
    field: &'raw str,
}

/// The relationships of each collection or single node, sorted by name.
pub(crate) type TreeNodesRelationships = HashMap<TreeNodeId, Vec<Relationship>>;

// The `$collection` value of a collection or single: `resourceType`, else the node name.
fn collection_value<'node>(node: &'node TreeNode<'_>) -> &'node str {
    tree_nodes_text(node, "resourceType").unwrap_or(&node.name)
}

fn written_relationships<'raw>(node: &'raw TreeNode<'_>) -> Vec<Written<'raw>> {
    let Some(JsonValue::Object(entries)) = node.settings.get("relationships") else {
        return Vec::new();
    };
    let mut written: Vec<Written<'raw>> = entries
        .iter()
        .filter_map(|(name, entry)| {
            let JsonValue::Object(entry) = entry else {
                return None;
            };
            let Some(JsonValue::String(collection)) = entry.get("collection") else {
                return None;
            };
            let field = match entry.get("field") {
                Some(JsonValue::String(field)) => field.as_str(),
                _ => name.as_str(),
            };

            Some(Written {
                name,
                collection,
                many: matches!(entry.get("many"), Some(JsonValue::Bool(true))),
                field,
            })
        })
        .collect();

    written.sort_by(|left, right| cmp_utf16(left.name, right.name));

    written
}

fn report(
    scope: &mut TreeNodesScope<'_, '_, '_>,
    rule: TreeNodesRule,
    origin: &Origin,
    message: String,
    fix: String,
    related: Vec<RelatedLocation>,
) -> Result<(), PassError> {
    scope
        .context
        .report(tree_nodes_error(TreeNodesDiagnosticOptions {
            rule,
            origin: tree_nodes_node_origin(origin)?,
            message,
            fix,
            related,
        }));

    Ok(())
}

// The origin of what is written at `pointer`, else the node's.
fn origin_at(node: &TreeNode<'_>, pointer: &str, scope: &TreeNodesScope<'_, '_, '_>) -> Origin {
    scope
        .context
        .origin(pointer)
        .unwrap_or_else(|| node.origin.clone())
}

// The member `get` of the collection with `value`, among the operations written so far.
fn member_get<'operations>(
    operations: &'operations [DraftOperation],
    value: &str,
) -> Option<&'operations DraftOperation> {
    operations.iter().find(|operation| {
        operation.op == Some(OpShorthand::Get)
            && operation
                .resource
                .as_ref()
                .is_some_and(|resource| resource.r#type == value && resource.id_param.is_some())
    })
}

// A member `get` whose path holds a parameter besides the id: the target is nested under a parent.
fn nested_under_parent(get: &DraftOperation) -> bool {
    let id_param = get
        .resource
        .as_ref()
        .and_then(|resource| resource.id_param.as_deref());

    get.params.as_ref().is_some_and(|params| {
        params
            .path
            .iter()
            .any(|param| Some(param.name.as_str()) != id_param)
    })
}

fn candidate_list(candidates: &[(TreeNodeId, &TreeNode<'_>)]) -> String {
    candidates
        .iter()
        .map(|(_, candidate)| candidate.pointer.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

// The one collection `written.collection` names, reported when it is none, several or a single.
fn resolve_target<'nodes, 'raw>(
    owner: &TreeNode<'_>,
    written: &Written<'_>,
    nodes: &'nodes TreeNodes<'raw>,
    scope: &mut TreeNodesScope<'_, '_, '_>,
) -> Result<Option<&'nodes TreeNode<'raw>>, PassError> {
    let at = pointer_below(
        &owner.pointer,
        &["relationships", written.name, "collection"],
    );
    let origin = origin_at(owner, &at, scope);
    let matching: Vec<(TreeNodeId, &TreeNode<'_>)> = nodes
        .iter()
        .filter(|(_, node)| {
            matches!(node.kind, TreeNodeKind::Collection | TreeNodeKind::Single)
                && collection_value(node) == written.collection
        })
        .collect();
    let collections: Vec<(TreeNodeId, &TreeNode<'_>)> = matching
        .iter()
        .filter(|(_, node)| node.kind == TreeNodeKind::Collection)
        .copied()
        .collect();

    match (collections.as_slice(), matching.len()) {
        ([(_, only)], _) => Ok(Some(only)),
        ([], 0) => {
            report(
                scope,
                TreeNodesRule::RelationshipTarget,
                &origin,
                format!(
                    "The relationship {} of {} points at the collection {}, which no collection of the api has.",
                    written.name, owner.name, written.collection
                ),
                "Name the target by its resourceType, or by its node name when it sets none."
                    .to_owned(),
                Vec::new(),
            )?;

            Ok(None)
        }
        ([], _) => {
            report(
                scope,
                TreeNodesRule::RelationshipTarget,
                &origin,
                format!(
                    "The relationship {} of {} points at {}, which is a single: a relationship points at a collection.",
                    written.name, owner.name, written.collection
                ),
                "Point the relationship at a collection with a member get.".to_owned(),
                Vec::new(),
            )?;

            Ok(None)
        }
        (several, _) => {
            report(
                scope,
                TreeNodesRule::RelationshipTarget,
                &origin,
                format!(
                    "The relationship {} of {} points at {}, which {} collections share ({}).",
                    written.name,
                    owner.name,
                    written.collection,
                    several.len(),
                    candidate_list(several)
                ),
                "Give each of them its own resourceType, then name the one you mean.".to_owned(),
                Vec::new(),
            )?;

            Ok(None)
        }
    }
}

// The target as the IR holds it: its id, its item and, when the api has its member get, its member path.
fn target_of(
    owner: &TreeNode<'_>,
    written: &Written<'_>,
    target: &TreeNode<'_>,
    scope: &mut TreeNodesScope<'_, '_, '_>,
) -> Result<Option<RelationshipTarget>, PassError> {
    let at = pointer_below(
        &owner.pointer,
        &["relationships", written.name, "collection"],
    );
    let origin = origin_at(owner, &at, scope);
    let id_param = tree_nodes_id_param(target, scope.context.raw.merged.get("schemas"));
    let (Some(id_param), true) = (id_param, target.settings.contains_key("item")) else {
        report(
            scope,
            TreeNodesRule::RelationshipTarget,
            &origin,
            format!(
                "The relationship {} of {} points at {}, which declares no id or no item.",
                written.name, owner.name, target.name
            ),
            "Declare id and item on the target collection.".to_owned(),
            Vec::new(),
        )?;

        return Ok(None);
    };
    let id_property =
        tree_nodes_text(target, "idProperty").map_or_else(|| id_param.clone(), str::to_owned);
    let value = collection_value(target).to_owned();
    let get = member_get(&scope.output.operations, &value);

    if get.is_some_and(nested_under_parent) {
        report(
            scope,
            TreeNodesRule::RelationshipTarget,
            &origin,
            format!(
                "The relationship {} of {} points at {}, whose member get sits under parent path parameters.",
                written.name, owner.name, target.name
            ),
            "Point the relationship at a collection reached by its id alone.".to_owned(),
            Vec::new(),
        )?;

        return Ok(None);
    }

    let member_path = get.and_then(|get| get.path.clone());
    let item = tree_nodes_answered_use(
        scope.schemas,
        &format!("{}/item", target.pointer),
        &Direction::Output,
    )?;

    Ok(Some(RelationshipTarget {
        r#type: value,
        id_param,
        id_property,
        item,
        member_path,
    }))
}

// What is wrong with the item property that carries the related records, `None` when it is right.
fn field_problem(
    property: &seampact_ir::Property,
    many: bool,
    target: &RelationshipTarget,
) -> Option<&'static str> {
    if !property.optional {
        return Some("is not optional");
    }

    let TypeUse::Ref(expected) = &target.item else {
        return Some("has no item to compare with");
    };
    let held = match (&property.r#type, many) {
        (TypeUse::Array(array), true) => &*array.items,
        (held, false) if property.nullable => held,
        (_, true) => return Some("is not a list"),
        (_, false) => return Some("is not nullable"),
    };

    match held {
        TypeUse::Ref(found) if found.schema == expected.schema => None,
        _ => Some("is not typed as the target's item"),
    }
}

// The field of one relationship against the owner's item: present, optional, typed, and no other property named
// like the relationship.
fn check_field(
    owner: &TreeNode<'_>,
    written: &Written<'_>,
    target: &RelationshipTarget,
    scope: &mut TreeNodesScope<'_, '_, '_>,
) -> Result<bool, PassError> {
    let at = pointer_below(&owner.pointer, &["relationships", written.name]);
    let origin = origin_at(owner, &at, scope);

    if !owner.settings.contains_key("item") {
        report(
            scope,
            TreeNodesRule::RelationshipField,
            &origin,
            format!(
                "The relationship {} of {} has no item to read the field {} from.",
                written.name, owner.name, written.field
            ),
            "Declare the item schema of the node.".to_owned(),
            Vec::new(),
        )?;

        return Ok(false);
    }

    let item_use = tree_nodes_answered_use(
        scope.schemas,
        &format!("{}/item", owner.pointer),
        &Direction::Output,
    )?;
    let draft = scope.draft;
    let Some(item) = tree_nodes_object_of(draft, Some(&item_use)) else {
        report(
            scope,
            TreeNodesRule::RelationshipField,
            &origin,
            format!(
                "The relationship {} of {} reads the field {} of an item that is no object.",
                written.name, owner.name, written.field
            ),
            "Declare the item as an object schema.".to_owned(),
            Vec::new(),
        )?;

        return Ok(false);
    };
    let expected = if written.many {
        "optional and a list of the target's item"
    } else {
        "optional, nullable and the target's item"
    };
    let property = item
        .properties
        .iter()
        .find(|property| property.name == written.field);
    let problem = match property {
        None => Some("is missing"),
        Some(property) => field_problem(property, written.many, target),
    };

    if let Some(problem) = problem {
        report(
            scope,
            TreeNodesRule::RelationshipField,
            &origin,
            format!(
                "The field {} of the relationship {} of {} {problem}: it must be {expected}.",
                written.field, written.name, owner.name
            ),
            format!(
                "Declare {} on the item {} as {expected}.",
                written.field, item.id
            ),
            Vec::new(),
        )?;

        return Ok(false);
    }

    if written.name != written.field
        && item
            .properties
            .iter()
            .any(|property| property.name == written.name)
    {
        report(
            scope,
            TreeNodesRule::RelationshipField,
            &origin,
            format!(
                "The relationship {} of {} has the name of another item property than its field {}.",
                written.name, owner.name, written.field
            ),
            "Rename the relationship, or set field to that property.".to_owned(),
            Vec::new(),
        )?;

        return Ok(false);
    }

    Ok(true)
}

fn relationship_of(
    owner: &TreeNode<'_>,
    written: &Written<'_>,
    nodes: &TreeNodes<'_>,
    scope: &mut TreeNodesScope<'_, '_, '_>,
) -> Result<Option<Relationship>, PassError> {
    let Some(target_node) = resolve_target(owner, written, nodes, scope)? else {
        return Ok(None);
    };
    let Some(target) = target_of(owner, written, target_node, scope)? else {
        return Ok(None);
    };

    if !check_field(owner, written, &target, scope)? {
        return Ok(None);
    }

    let at = pointer_below(&owner.pointer, &["relationships", written.name]);

    Ok(Some(Relationship {
        name: written.name.to_owned(),
        field: written.field.to_owned(),
        many: written.many,
        target,
        origin: origin_at(owner, &at, scope),
    }))
}

// A relay route's relationships still hold the member paths of the api they come from. A path stays only when this
// api relays that member get, and becomes the path of the relay route.
fn rewrite_relayed_member_paths(scope: &mut TreeNodesScope<'_, '_, '_>) {
    let relayed_gets: Vec<(String, String, String)> = scope
        .output
        .operations
        .iter()
        .filter_map(|operation| {
            let relays = operation.relays.as_ref()?;
            let (method, relayed_path) = tree_nodes_relayed_route(relays, scope)?;

            (method == HttpMethod::Get)
                .then(|| Some((relays.api.clone(), relayed_path, operation.path.clone()?)))
                .flatten()
        })
        .collect();

    for operation in &mut scope.output.operations {
        let Some(api) = operation.relays.as_ref().map(|relays| relays.api.clone()) else {
            continue;
        };
        let relationships = operation
            .resource
            .as_mut()
            .and_then(|resource| resource.relationships.as_mut());

        for relationship in relationships.into_iter().flatten() {
            relationship.target.member_path =
                relationship.target.member_path.take().and_then(|relayed| {
                    relayed_gets
                        .iter()
                        .find(|(gets_api, path, _)| *gets_api == api && *path == relayed)
                        .map(|(_, _, own_path)| own_path.clone())
                });
        }
    }
}

/// Resolves the relationships of every collection and single, reports the refused ones, and writes the rest on the
/// resource of each operation, whose node is `resource_nodes[index]`.
///
/// # Errors
///
/// An internal error for a schema answer or an origin the run lacks.
pub(crate) fn tree_nodes_relationships(
    nodes: &TreeNodes<'_>,
    resource_nodes: &[Option<TreeNodeId>],
    scope: &mut TreeNodesScope<'_, '_, '_>,
) -> Result<(), PassError> {
    let mut resolved: TreeNodesRelationships = HashMap::new();

    for (node_id, owner) in nodes.iter() {
        if !matches!(owner.kind, TreeNodeKind::Collection | TreeNodeKind::Single) {
            continue;
        }

        let mut relationships = Vec::new();

        for written in written_relationships(owner) {
            relationships.extend(relationship_of(owner, &written, nodes, scope)?);
        }

        if !relationships.is_empty() {
            resolved.insert(node_id, relationships);
        }
    }

    for (operation, resource_node) in scope.output.operations.iter_mut().zip(resource_nodes) {
        let relationships = resource_node.and_then(|node| resolved.get(&node));

        if let (Some(resource), Some(relationships)) = (operation.resource.as_mut(), relationships)
        {
            resource.relationships = Some(relationships.clone());
        }
    }

    rewrite_relayed_member_paths(scope);

    Ok(())
}
