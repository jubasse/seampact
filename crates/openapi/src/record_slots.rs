//! The record slots of a body template: `$id` and `$fields` of an item, `$itemId` and `$itemFields`
//! of a page element. Each reads the property the operation's resource names as its id.

use seampact_ir::{KnownSchemaRef, Operation, TypeUse};
use seampact_json::{JsonObject, JsonValue};
use seampact_target::IrLocation;

use crate::OpenApiError;
use crate::emit_context::{EmitContext, SchemaVariant};
use crate::relationship_slots::hidden_relationship_fields;
use crate::schemas::{object_schema, property_schema};
use crate::templates::{SlotSchemas, SlotValue};

/// Which slot names a record's id and fields take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordSlotNames {
    /// The item of a response: `$id` and `$fields`.
    Item,
    /// An element of a page, inside `$each`: `$itemId` and `$itemFields`.
    Element,
}

impl RecordSlotNames {
    /// The slot that holds the record's id.
    const fn id(self) -> &'static str {
        match self {
            Self::Item => "id",
            Self::Element => "itemId",
        }
    }

    /// The slot that holds the record without its id member.
    const fn fields(self) -> &'static str {
        match self {
            Self::Item => "fields",
            Self::Element => "itemFields",
        }
    }
}

/// The id slot and the fields of a record.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RecordSchemas {
    /// The record's id, as the slot that reads it.
    pub(crate) id: SlotValue,
    /// The record without its id property and the properties that are hidden.
    pub(crate) fields: JsonObject,
}

/// Adds the id and fields slots of `record` to `slots`.
///
/// A record without the id property writes none: a template reading one is refused where it reads it. The
/// relationship fields of an operation that derives the include parameter are left out of the fields.
///
/// # Errors
///
/// As the writers of a property schema and of an object schema.
pub(crate) fn add_record_slots(
    context: &mut EmitContext<'_>,
    slots: &mut SlotSchemas,
    names: RecordSlotNames,
    operation: &Operation,
    record: &TypeUse,
) -> Result<(), OpenApiError> {
    let Some(resource) = &operation.resource else {
        return Ok(());
    };
    let Some(id_property) = resource.id_property.as_ref().or(resource.id_param.as_ref()) else {
        return Ok(());
    };
    let hidden = hidden_relationship_fields(operation);
    let Some(schemas) = record_schemas(context, id_property, record, &hidden)? else {
        return Ok(());
    };

    slots.insert(names.id().to_owned(), schemas.id);
    slots.insert(names.fields().to_owned(), SlotValue::always(schemas.fields));

    Ok(())
}

/// The id slot and the fields of `record`, a reference to an object schema that has `id_property`, with the
/// `hidden` properties left out of the fields; `None` for any other record.
///
/// # Errors
///
/// As the writers of a property schema and of an object schema.
pub(crate) fn record_schemas(
    context: &mut EmitContext<'_>,
    id_property: &str,
    record: &TypeUse,
    hidden: &[&str],
) -> Result<Option<RecordSchemas>, OpenApiError> {
    let ir = context.ir;
    let TypeUse::Ref(reference) = record else {
        return Ok(None);
    };
    let Some(declared) = ir.schemas.get(reference.schema.as_str()) else {
        return Ok(None);
    };
    let Ok(KnownSchemaRef::Object(object)) = KnownSchemaRef::try_from(declared) else {
        return Ok(None);
    };
    let Some(index) = object
        .properties
        .iter()
        .position(|property| property.name == id_property)
    else {
        return Ok(None);
    };
    let Some(property) = object.properties.get(index) else {
        return Ok(None);
    };
    let location = IrLocation::schema_location(reference.schema.as_str());
    let id_schema = property_schema(
        context,
        property,
        SchemaVariant::Shared,
        &location.below(&["properties", &index.to_string()]),
    )?;
    let id = if property.optional {
        SlotValue::maybe(id_schema)
    } else {
        SlotValue::always(id_schema)
    };
    let record_schema = object_schema(context, object, SchemaVariant::Shared, &location)?;
    let left_out: Vec<&str> = hidden
        .iter()
        .copied()
        .chain(std::iter::once(id_property))
        .collect();

    Ok(Some(RecordSchemas {
        id,
        fields: without_properties(record_schema, &left_out),
    }))
}

/// The schema of `record` as an operation that derives the include parameter writes it: inline, without its
/// relationship fields. Any other operation, or a record that is no object reference, keeps `schema`.
///
/// # Errors
///
/// As the writer of an object schema.
pub(crate) fn visible_record_schema(
    context: &mut EmitContext<'_>,
    operation: &Operation,
    record: &TypeUse,
    schema: JsonObject,
) -> Result<JsonObject, OpenApiError> {
    let hidden = hidden_relationship_fields(operation);

    if hidden.is_empty() {
        return Ok(schema);
    }

    let ir = context.ir;
    let TypeUse::Ref(reference) = record else {
        return Ok(schema);
    };
    let Some(declared) = ir.schemas.get(reference.schema.as_str()) else {
        return Ok(schema);
    };
    let Ok(KnownSchemaRef::Object(object)) = KnownSchemaRef::try_from(declared) else {
        return Ok(schema);
    };
    let location = IrLocation::schema_location(reference.schema.as_str());
    let inline = object_schema(context, object, SchemaVariant::Shared, &location)?;

    Ok(without_properties(inline, &hidden))
}

/// The object schema with the named properties and their `required` entries left out.
fn without_properties(mut record: JsonObject, names: &[&str]) -> JsonObject {
    if let Some(JsonValue::Object(properties)) = record.get_mut("properties") {
        for name in names {
            properties.remove(name);
        }
    }

    let required: Vec<JsonValue> = record
        .array_member("required")
        .iter()
        .filter(|name| !matches!(name, JsonValue::String(text) if names.contains(&text.as_str())))
        .cloned()
        .collect();

    if required.is_empty() {
        record.remove("required");
    } else {
        record.insert("required".to_owned(), JsonValue::Array(required));
    }

    record
}

#[cfg(test)]
mod tests {
    use crate::EmitterOptions;
    use crate::emit_context::{create_emit_context, fixture_ir};

    use super::*;

    // The slots `add_record_slots` writes for the ledger's `entry_get`, whose `Entry` record has the
    // id property `entryId`.
    fn slots_of_entry_get(
        names: RecordSlotNames,
        keep_resource: bool,
    ) -> Result<SlotSchemas, Box<dyn std::error::Error>> {
        let ir = fixture_ir()?;
        let options = EmitterOptions::default();
        let mut context = create_emit_context(&ir, &options);
        let mut operation = ir
            .operations
            .iter()
            .find(|operation| operation.id.as_str() == "entry_get")
            .ok_or("no entry_get")?
            .clone();
        let body = operation
            .responses
            .iter()
            .find_map(|response| response.body.clone())
            .ok_or("no response body")?;
        let mut slots = SlotSchemas::new();

        if !keep_resource {
            operation.resource = None;
        }

        add_record_slots(&mut context, &mut slots, names, &operation, &body)?;

        Ok(slots)
    }

    #[test]
    fn an_item_has_its_id_and_its_fields_without_the_id() -> Result<(), Box<dyn std::error::Error>>
    {
        let slots = slots_of_entry_get(RecordSlotNames::Item, true)?;
        let fields = slots.get("fields").ok_or("no `$fields` slot")?;
        let properties = fields
            .schema
            .object_member("properties")
            .ok_or("no properties")?;

        assert!(slots.contains_key("id"));
        assert_eq!(
            properties.keys().map(String::as_str).collect::<Vec<_>>(),
            ["kind", "amount", "postedAt"]
        );
        assert!(
            !fields
                .schema
                .array_member("required")
                .contains(&JsonValue::text("entryId"))
        );

        Ok(())
    }

    #[test]
    fn a_page_element_has_its_item_id_and_item_fields() -> Result<(), Box<dyn std::error::Error>> {
        let slots = slots_of_entry_get(RecordSlotNames::Element, true)?;

        assert_eq!(
            slots.keys().map(String::as_str).collect::<Vec<_>>(),
            ["itemId", "itemFields"]
        );

        Ok(())
    }

    #[test]
    fn a_route_of_no_resource_has_no_id_to_read() -> Result<(), Box<dyn std::error::Error>> {
        assert!(slots_of_entry_get(RecordSlotNames::Item, false)?.is_empty());

        Ok(())
    }

    fn record_with_required(required: &[&str]) -> JsonObject {
        JsonObject::from_members([
            (
                "properties",
                JsonValue::Object(JsonObject::from_members([
                    ("taskId", JsonValue::Object(JsonObject::new())),
                    ("title", JsonValue::Object(JsonObject::new())),
                ])),
            ),
            (
                "required",
                JsonValue::Array(required.iter().map(|name| JsonValue::text(name)).collect()),
            ),
        ])
    }

    #[test]
    fn the_fields_of_a_record_leave_out_its_id_property_and_its_required_entry() {
        let fields = without_properties(record_with_required(&["taskId", "title"]), &["taskId"]);

        assert_eq!(
            fields
                .object_member("properties")
                .map(|properties| properties.keys().cloned().collect::<Vec<_>>()),
            Some(vec!["title".to_owned()])
        );
        assert_eq!(fields.array_member("required"), [JsonValue::text("title")]);
    }

    #[test]
    fn a_record_whose_only_required_member_is_its_id_has_no_required_list() {
        let fields = without_properties(record_with_required(&["taskId"]), &["taskId"]);

        assert!(!fields.contains_key("required"));
    }
}
