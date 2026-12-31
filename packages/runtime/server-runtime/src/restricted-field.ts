// Where a restricted field sits in a value: the walk of a field right's pointer that both the input step (step 7)
// and the output projection (step 10) use to remove the field from each object the caller has no right to.
import { isPlainObject } from "./plain-object.js";

const EACH_VALUE = "*";

/** Whether the caller is denied the field of this holder; asked only of an object that has the field. */
export type FieldDenialTest = (holder: Readonly<Record<string, unknown>>) => Promise<boolean>;

// In a pointer such as `/items/*/effort`, `*` stands for each array item or map value.

/**
 * The value without the member a field pointer names, in each object the test denies. The given value is never
 * changed: what holds a removed member is copied.
 */
export async function withoutDeniedField(
  value: unknown,
  pointer: string,
  isDenied: FieldDenialTest,
): Promise<unknown> {
  return withoutDeniedMember(value, pointer.split("/").slice(1).map(unescapePointer), isDenied);
}

async function withoutDeniedMember(
  value: unknown,
  segments: readonly string[],
  isDenied: FieldDenialTest,
): Promise<unknown> {
  const [segment, ...rest] = segments;

  if (segment === undefined) return value;

  // A pointer starts at the schema, so the value may be a list of it: the pointer then holds in each item.
  if (Array.isArray(value)) {
    const itemSegments = segment === EACH_VALUE ? rest : segments;
    const items: unknown[] = [];

    for (const item of value) items.push(await withoutDeniedMember(item, itemSegments, isDenied));

    return items;
  }

  if (!isPlainObject(value)) return value;

  // The last segment is always a member's name, even one named `*`.
  if (rest.length > 0 && segment === EACH_VALUE) {
    const entries: [string, unknown][] = [];

    for (const [key, held] of Object.entries(value)) {
      entries.push([key, await withoutDeniedMember(held, rest, isDenied)]);
    }

    return Object.fromEntries(entries);
  }

  if (!Object.hasOwn(value, segment)) return value;

  if (rest.length > 0) {
    return { ...value, [segment]: await withoutDeniedMember(value[segment], rest, isDenied) };
  }

  if (!(await isDenied(value))) return value;

  return Object.fromEntries(Object.entries(value).filter(([member]) => member !== segment));
}

function unescapePointer(segment: string): string {
  return segment.replaceAll("~1", "/").replaceAll("~0", "~");
}
