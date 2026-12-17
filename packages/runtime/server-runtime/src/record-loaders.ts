// The record loaders an app registers per resource: the boundary loads the record before a route check and passes it
// to the decider as `subject.record` (ADR 0012 section 01).
import type { Awaitable, OperationRef, RequestView, ResolvedScope } from "@seampact/hooks";
import type { BootProblem } from "./boundary-hooks.js";
import { isPlainObject } from "./plain-object.js";

/** What a loader sees besides the id: the caller and the request, to scope the lookup. */
export interface RecordLoadContext {
  readonly principal: unknown;
  readonly scopes: readonly ResolvedScope[];
  readonly operation: OperationRef;
  readonly request: RequestView;
}

/** Loads the record of one resource by id; undefined when there is none, and the decider then sees the id only. */
export type RecordLoader = (id: unknown, context: RecordLoadContext) => Awaitable<unknown>;

/** The loaders by resource type, the `type` of a right's subject. */
export type RecordLoaders = Readonly<Record<string, RecordLoader>>;

export const LOADERS_OPTION = "loaders";

/** The boot problems of a `loaders` option: not an object, or a resource whose loader is no function. */
export function recordLoadersProblems(value: unknown): BootProblem[] {
  if (value === undefined) return [];

  if (!isPlainObject(value)) {
    return [
      {
        problem: `'${LOADERS_OPTION}' is not an object`,
        fix: `pass \`${LOADERS_OPTION}: { <resource>: async (id, context) => record }\`, or leave it out`,
      },
    ];
  }

  return Object.entries(value)
    .filter(([, loader]) => typeof loader !== "function")
    .map(([resource]) => ({
      problem: `the loader of '${resource}' is not a function`,
      fix: `register \`${LOADERS_OPTION}.${resource}: async (id, context) => record\``,
    }));
}
