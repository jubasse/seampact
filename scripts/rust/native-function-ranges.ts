import type { TypeScriptFunction } from "./trace.ts";

/** Overloads and accessors of one name are one function spanning all of them, as the TypeScript listing has it. */
export function mergeSameNames(found: TypeScriptFunction[]): TypeScriptFunction[] {
  const byName = new Map<string, TypeScriptFunction>();

  for (const candidate of found) {
    const known = byName.get(candidate.name);

    byName.set(
      candidate.name,
      known === undefined
        ? candidate
        : {
            name: candidate.name,
            startLine: Math.min(known.startLine, candidate.startLine),
            endLine: Math.max(known.endLine, candidate.endLine),
          },
    );
  }

  return [...byName.values()];
}
