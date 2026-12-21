//! The relationship slots of a body template: `$relationships` and `$included` of an item or a page,
//! `$itemRelationships` of a page element, and the relationship fields that leave the record slots of an
//! operation that derives the include parameter.

use indexmap::IndexMap;
use seampact_ir::{ContractIr, Operation, Relationship, WireFormat};
use seampact_json::{JsonObject, JsonValue};
use seampact_target::IrLocation;

use crate::OpenApiError;
use crate::body_slots::{constant_slot, url_schema};
use crate::emit_context::{EmitContext, SchemaVariant, refuse_inconsistent};
use crate::record_slots::{RecordSchemas, record_schemas};
use crate::schemas::{nullable_schema, type_use_schema};
use crate::templates::{SlotSchemas, SlotValue, template_schema};

/// The slot of an item body that holds the requested relationships.
pub(crate) const RELATIONSHIPS_SLOT: &str = "relationships";

/// The same slot over an element of a page.
pub(crate) const ITEM_RELATIONSHIPS_SLOT: &str = "itemRelationships";

/// The slot that holds the related records of the body.
pub(crate) const INCLUDED_SLOT: &str = "included";

/// The slot that holds the collection value of an element.
pub(crate) const ITEM_COLLECTION_SLOT: &str = "itemCollection";

const LINKAGE_SLOT: &str = "linkage";
const ITEM_ID_SLOT: &str = "itemId";
const ITEM_FIELDS_SLOT: &str = "itemFields";
const ITEM_SELF_SLOT: &str = "itemSelf";

/// The slots an operation under a format with the include role adds to its body.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RelationshipSlots {
    /// `$relationships` of an item, `$itemRelationships` of a page element.
    pub(crate) relationships: SlotValue,
    /// `$included`.
    pub(crate) included: SlotValue,
}

impl RelationshipSlots {
    fn never_sent() -> Self {
        Self {
            relationships: SlotValue::never_sent(),
            included: SlotValue::never_sent(),
        }
    }
}

/// The relationship fields of the operation's resource when the operation derives the include parameter:
/// they reach the wire only through the relationship slots.
pub(crate) fn hidden_relationship_fields(operation: &Operation) -> Vec<&str> {
    if operation.include.is_none() {
        return Vec::new();
    }

    operation
        .resource
        .iter()
        .flat_map(|resource| resource.relationships.iter().flatten())
        .map(|relationship| relationship.field.as_str())
        .collect()
}

/// The relationship fields the resources of `collection` declare, whichever operation lists them.
fn relationship_fields_of<'ir>(ir: &'ir ContractIr, collection: &str) -> Vec<&'ir str> {
    let mut fields: Vec<&str> = ir
        .operations
        .iter()
        .filter_map(|operation| operation.resource.as_ref())
        .filter(|resource| resource.r#type == collection)
        .flat_map(|resource| resource.relationships.iter().flatten())
        .map(|relationship| relationship.field.as_str())
        .collect();

    fields.sort_unstable();
    fields.dedup();

    fields
}

/// What a relationship's target contributes to the slots.
struct TargetRecord {
    collection: String,
    schemas: RecordSchemas,
    record: JsonObject,
    has_member_path: bool,
}

fn target_record(
    context: &mut EmitContext<'_>,
    relationship: &Relationship,
    location: &IrLocation,
) -> Result<Option<TargetRecord>, OpenApiError> {
    let ir = context.ir;
    let target = &relationship.target;
    let hidden = relationship_fields_of(ir, &target.r#type);
    let Some(schemas) = record_schemas(context, &target.id_property, &target.item, &hidden)? else {
        refuse_inconsistent(
            context,
            "relationship.target",
            &format!(
                "The relationship {} points at an item that is no object with the id property {}",
                relationship.name, target.id_property
            ),
            location,
        );

        return Ok(None);
    };
    let record = type_use_schema(
        context,
        &target.item,
        SchemaVariant::Shared,
        &location.below(&["target", "item"]),
    )?;

    Ok(Some(TargetRecord {
        collection: target.r#type.clone(),
        schemas,
        record,
        has_member_path: target.member_path.is_some(),
    }))
}

/// The schema of the linkage of one relationship: the identifier of the related record, an array of them for
/// `many`, or `null` for an empty to-one.
fn linkage_schema(
    context: &mut EmitContext<'_>,
    relationship: &Relationship,
    target: &TargetRecord,
    format: &WireFormat,
    location: &IrLocation,
) -> Result<Option<JsonObject>, OpenApiError> {
    let Some(identifier) = &format.identifier else {
        return Ok(None);
    };
    let mut slots = SlotSchemas::from_iter([
        ("collection".to_owned(), constant_slot(&target.collection)),
        ("id".to_owned(), target.schemas.id.clone()),
        (
            "fields".to_owned(),
            SlotValue::always(target.schemas.fields.clone()),
        ),
    ]);

    if target.has_member_path {
        slots.insert("self".to_owned(), SlotValue::always(url_schema(context)));
    }

    let Some(written) = template_schema(
        context,
        identifier,
        &slots,
        &format.absent,
        &location.below(&["identifier"]),
    )?
    else {
        return Ok(None);
    };

    if relationship.many {
        return Ok(Some(JsonObject::from_members([
            ("type", JsonValue::text("array")),
            ("items", JsonValue::Object(written.schema)),
        ])));
    }

    Ok(Some(nullable_schema(written.schema)))
}

/// The slots of the relationships of `operation` under `format`, or `None` when the format has no include
/// role. An operation that derives no include parameter has no value for them.
///
/// `base` holds the slots every `$as` over `$included` also reads.
///
/// # Errors
///
/// As the writers of a type use schema and of a template schema.
pub(crate) fn relationship_slots(
    context: &mut EmitContext<'_>,
    operation: &Operation,
    format: &WireFormat,
    base: &SlotSchemas,
) -> Result<Option<RelationshipSlots>, OpenApiError> {
    let has_role = format
        .request
        .as_ref()
        .is_some_and(|request| request.include.is_some());

    if !has_role {
        return Ok(None);
    }

    let relationships = operation
        .include
        .as_ref()
        .and(operation.resource.as_ref())
        .and_then(|resource| resource.relationships.as_deref());
    let (Some(relationships), Some(relationship_template)) = (relationships, &format.relationship)
    else {
        return Ok(Some(RelationshipSlots::never_sent()));
    };
    let format_location = IrLocation::root().below(&["formats", format.id.as_str()]);
    let mut properties = JsonObject::new();
    let mut targets: IndexMap<String, TargetRecord> = IndexMap::new();

    for (index, relationship) in relationships.iter().enumerate() {
        let location = IrLocation::root().below(&[
            "operations",
            operation.id.as_str(),
            "resource",
            "relationships",
            &index.to_string(),
        ]);
        let Some(target) = target_record(context, relationship, &location)? else {
            continue;
        };
        let Some(linkage) =
            linkage_schema(context, relationship, &target, format, &format_location)?
        else {
            continue;
        };
        let linkage_slots =
            SlotSchemas::from_iter([(LINKAGE_SLOT.to_owned(), SlotValue::always(linkage))]);

        if let Some(written) = template_schema(
            context,
            relationship_template,
            &linkage_slots,
            &format.absent,
            &format_location.below(&["relationship"]),
        )? {
            properties.insert(relationship.name.clone(), JsonValue::Object(written.schema));
        }

        targets.entry(target.collection.clone()).or_insert(target);
    }

    let relationships_schema = JsonObject::from_members([
        ("type", JsonValue::text("object")),
        ("properties", JsonValue::Object(properties)),
    ]);

    Ok(Some(RelationshipSlots {
        relationships: SlotValue::maybe(relationships_schema),
        included: included_slot(context, &targets, base),
    }))
}

/// `$included`: the related records of every target, each `$as` element reading its own target's slots.
///
/// Several targets give the union of their schemas, since one template renders every element.
fn included_slot(
    context: &EmitContext<'_>,
    targets: &IndexMap<String, TargetRecord>,
    base: &SlotSchemas,
) -> SlotValue {
    let collections: Vec<JsonValue> = targets.keys().map(|name| JsonValue::text(name)).collect();
    let collection_slot = match collections.as_slice() {
        [only] => SlotValue::always(JsonObject::from_members([("const", only.clone())])),
        _ => SlotValue::always(JsonObject::from_members([(
            "enum",
            JsonValue::Array(collections),
        )])),
    };
    let ids = one_of_distinct(
        targets
            .values()
            .map(|target| target.schemas.id.schema.clone()),
    );
    let fields = one_of_distinct(targets.values().map(|target| target.schemas.fields.clone()));
    let records = one_of_distinct(targets.values().map(|target| target.record.clone()));
    let mut element = base.clone();

    element.insert(ITEM_COLLECTION_SLOT.to_owned(), collection_slot);
    element.insert(ITEM_ID_SLOT.to_owned(), SlotValue::always(ids));
    element.insert(ITEM_FIELDS_SLOT.to_owned(), SlotValue::always(fields));
    element.insert(ITEM_RELATIONSHIPS_SLOT.to_owned(), SlotValue::never_sent());

    if !targets.is_empty() && targets.values().all(|target| target.has_member_path) {
        element.insert(
            ITEM_SELF_SLOT.to_owned(),
            SlotValue::always(url_schema(context)),
        );
    }

    let array_schema = JsonObject::from_members([
        ("type", JsonValue::text("array")),
        ("items", JsonValue::Object(records)),
    ]);

    SlotValue {
        element: Some(element),
        ..SlotValue::maybe(array_schema)
    }
}

/// The one schema, or `anyOf` the distinct ones.
fn one_of_distinct(schemas: impl Iterator<Item = JsonObject>) -> JsonObject {
    let mut distinct: Vec<JsonObject> = Vec::new();

    for schema in schemas {
        if !distinct.contains(&schema) {
            distinct.push(schema);
        }
    }

    match distinct.as_slice() {
        [] => JsonObject::new(),
        [only] => only.clone(),
        _ => JsonObject::from_members([(
            "anyOf",
            JsonValue::Array(distinct.into_iter().map(JsonValue::Object).collect()),
        )]),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::EmitterOptions;
    use crate::emit_context::{create_emit_context, fixture_ir_edited};
    use crate::templates::SlotPresence;

    use super::*;

    fn slot(name: &str) -> Value {
        json!({ "kind": "slot", "path": [], "slot": name })
    }

    fn text(value: &str) -> Value {
        json!({ "kind": "text", "text": value })
    }

    fn member(name: &str, value: &Value) -> Value {
        json!({ "name": text(name), "value": value })
    }

    // The ledger's `entry_get` under a format with the include role, whose resource relates to its own entries.
    fn relating_ir(
        keep_include: bool,
    ) -> Result<seampact_ir::ContractIr, Box<dyn std::error::Error>> {
        fixture_ir_edited(|document| {
            let format = &mut document["formats"]["house"];

            format["request"] =
                json!({ "include": { "in": "query", "name": "include", "style": "comma" } });
            format["identifier"] = json!({ "kind": "object", "members": [
                member("type", &slot("collection")),
                member("id", &slot("id")),
            ] });
            format["relationship"] =
                json!({ "kind": "object", "members": [member("data", &slot("linkage"))] });

            let operations = document["operations"].as_array_mut();
            let Some(operation) = operations
                .into_iter()
                .flatten()
                .find(|operation| operation["id"] == "entry_get")
            else {
                return;
            };

            operation["resource"]["relationships"] = json!([{
                "name": "related",
                "field": "related",
                "many": true,
                "origin": { "layer": "api", "pointer": "/surfaces/app/routes/entries/relationships/related" },
                "target": {
                    "type": "entries",
                    "idParam": "entryId",
                    "idProperty": "entryId",
                    "item": { "kind": "ref", "schema": "Entry" },
                },
            }]);

            if keep_include {
                operation["include"] = json!({
                    "param": "include",
                    "derivedFrom": { "derivation": "format.include", "from": [] },
                });
            }
        })
    }

    fn slots_of_entry_get(
        keep_include: bool,
    ) -> Result<Option<RelationshipSlots>, Box<dyn std::error::Error>> {
        let ir = relating_ir(keep_include)?;
        let options = EmitterOptions::default();
        let mut context = create_emit_context(&ir, &options);
        let operation = ir
            .operations
            .iter()
            .find(|operation| operation.id.as_str() == "entry_get")
            .ok_or("no entry_get")?;
        let format = ir.formats.get("house").ok_or("no house format")?;

        Ok(relationship_slots(
            &mut context,
            operation,
            format,
            &SlotSchemas::new(),
        )?)
    }

    #[test]
    fn an_operation_with_the_include_parameter_has_the_linkage_of_each_relationship()
    -> Result<(), Box<dyn std::error::Error>> {
        let slots = slots_of_entry_get(true)?.ok_or("no relationship slots")?;
        let related = slots
            .relationships
            .schema
            .object_member("properties")
            .and_then(|properties| properties.object_member("related"))
            .ok_or("no `related` relationship")?;
        let linkage = related
            .object_member("properties")
            .and_then(|properties| properties.object_member("data"))
            .ok_or("no linkage")?;

        assert_eq!(slots.relationships.presence, SlotPresence::Maybe);
        assert_eq!(linkage.text_member("type"), Some("array"));
        assert_eq!(slots.included.presence, SlotPresence::Maybe);

        let element = slots.included.element.ok_or("no element slots")?;

        assert_eq!(
            element
                .get(ITEM_COLLECTION_SLOT)
                .and_then(|value| value.schema.text_member("const")),
            Some("entries")
        );
        assert_eq!(
            element
                .get(ITEM_RELATIONSHIPS_SLOT)
                .map(|value| value.presence),
            Some(SlotPresence::Never),
            "an included record has no relationships of its own"
        );

        Ok(())
    }

    #[test]
    fn an_operation_without_the_include_parameter_has_no_value_for_the_slots()
    -> Result<(), Box<dyn std::error::Error>> {
        let slots = slots_of_entry_get(false)?.ok_or("no relationship slots")?;

        assert_eq!(slots.relationships.presence, SlotPresence::Never);
        assert_eq!(slots.included.presence, SlotPresence::Never);

        Ok(())
    }

    #[test]
    fn the_relationship_fields_of_an_operation_with_the_include_parameter_are_hidden()
    -> Result<(), Box<dyn std::error::Error>> {
        let with_include = relating_ir(true)?;
        let without_include = relating_ir(false)?;
        let entry_get = |ir: &seampact_ir::ContractIr| {
            ir.operations
                .iter()
                .find(|operation| operation.id.as_str() == "entry_get")
                .cloned()
        };
        let with_include = entry_get(&with_include).ok_or("no entry_get")?;
        let without_include = entry_get(&without_include).ok_or("no entry_get")?;

        assert_eq!(hidden_relationship_fields(&with_include), ["related"]);
        assert_eq!(
            hidden_relationship_fields(&without_include),
            Vec::<&str>::new()
        );

        Ok(())
    }
}
