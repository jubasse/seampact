import type { ContractIR, Operation } from "@seampact/spec/ir";
import { expect, it } from "vitest";
import { createEmitContext } from "./emit-context.js";
import { DEFAULT_EMITTER_OPTIONS } from "./emitter-options.js";
import { readGoldenIr } from "./golden-documents.test-support.js";
import { isJsonObject, type JsonValue } from "./json-value.js";
import { addRecordSlots, ELEMENT_RECORD_SLOTS, ITEM_RECORD_SLOTS } from "./record-slots.js";
import type { SlotValue } from "./templates.js";

// The record slots of a body template: an item's `$id` and `$fields`, a page element's `$itemId` and `$itemFields`.

function slotsOf(
  names: typeof ITEM_RECORD_SLOTS,
  edit: (operation: Operation) => void = () => undefined,
): Map<string, SlotValue> {
  const ir: ContractIR = readGoldenIr("reference/tasks");
  const operation = ir.operations.find((candidate) => candidate.id === "getTask");
  const body = operation?.responses[0]?.body;

  if (operation === undefined || body === undefined) throw new Error("the golden has no getTask");

  edit(operation);

  const slots = new Map<string, SlotValue>();

  addRecordSlots(createEmitContext(ir, DEFAULT_EMITTER_OPTIONS), slots, names, operation, body);

  return slots;
}

function memberNames(value: JsonValue | undefined): string[] {
  return isJsonObject(value) ? Object.keys(value) : [];
}

it("gives an item its id and its fields without the id", () => {
  const slots = slotsOf(ITEM_RECORD_SLOTS);
  const fields = slots.get("fields")?.schema ?? {};

  expect(slots.get("id")?.presence).toBe("always");
  expect(memberNames(fields.properties)).toEqual([
    "title",
    "state",
    "effort",
    "version",
    "createdAt",
  ]);
  expect(fields.required).not.toContain("taskId");
});

it("names a page element's slots with the item prefix", () => {
  expect([...slotsOf(ELEMENT_RECORD_SLOTS).keys()]).toEqual(["itemId", "itemFields"]);
});

it("writes no slot for a route whose resource names no id", () => {
  const slots = slotsOf(ITEM_RECORD_SLOTS, (operation) => {
    delete operation.resource;
  });

  expect(slots.size).toBe(0);
});
