import { below, schemaLocation } from "@seampact/codegen-core";
import { isKnownVariant, type ObjectSchema, type Operation, type TypeUse } from "@seampact/spec/ir";
import type { EmitContext } from "./emit-context.js";
import { isJsonObject, type JsonObject } from "./json-value.js";
import { objectSchema, propertySchema } from "./schemas.js";
import type { SlotValue } from "./templates.js";

// The record slots of a body template (ADR 0002 section 13): `$id` and `$fields` of an item, `$itemId` and
// `$itemFields` of a page element. Each reads the property the operation's resource names as its id.

/** Which slot names a record's id and fields take: the item's, or an element's inside `$each`. */
export type RecordSlotNames =
  | { readonly id: "id"; readonly fields: "fields" }
  | { readonly id: "itemId"; readonly fields: "itemFields" };

export const ITEM_RECORD_SLOTS: RecordSlotNames = { id: "id", fields: "fields" };

export const ELEMENT_RECORD_SLOTS: RecordSlotNames = { id: "itemId", fields: "itemFields" };

/** Adds the id and fields slots of one record; a record without the id property gets none. */
export function addRecordSlots(
  context: EmitContext,
  slots: Map<string, SlotValue>,
  names: RecordSlotNames,
  operation: Operation,
  record: TypeUse,
): void {
  const idProperty = operation.resource?.idProperty ?? operation.resource?.idParam;
  const named = namedObjectOf(context, record);

  if (idProperty === undefined || named === undefined) return;

  const index = named.schema.properties.findIndex((property) => property.name === idProperty);
  const property = named.schema.properties[index];

  // A template reading a slot the record lacks is refused where it reads it.
  if (property === undefined) return;

  const location = schemaLocation(named.id);

  slots.set(names.id, {
    schema: propertySchema(context, property, "shared", below(location, "properties", index)),
    presence: property.optional ? "maybe" : "always",
  });
  slots.set(names.fields, {
    schema: fieldsSchema(objectSchema(context, named.schema, "shared", location), idProperty),
    presence: "always",
  });
}

function namedObjectOf(
  context: EmitContext,
  record: TypeUse,
): { id: string; schema: ObjectSchema } | undefined {
  if (record.kind !== "ref" || !("schema" in record)) return undefined;

  const named = context.ir.schemas[record.schema];

  if (named === undefined || !isKnownVariant("Schema", named) || named.kind !== "object")
    return undefined;

  return { id: record.schema, schema: named };
}

// The record without its id member: the object schema with that property and its `required` entry left out.
function fieldsSchema(record: JsonObject, idProperty: string): JsonObject {
  const properties = record.properties;

  if (isJsonObject(properties)) delete properties[idProperty];

  const required = Array.isArray(record.required)
    ? record.required.filter((name) => name !== idProperty)
    : [];

  if (required.length > 0) record.required = required;
  else delete record.required;

  return record;
}
