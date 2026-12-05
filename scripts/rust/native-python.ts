import { mergeSameNames } from "./native-function-ranges.ts";
import { maskPython } from "./native-source-mask.ts";
import type { TypeScriptFunction } from "./trace.ts";

const DEFINITION = /^(?:async\s+)?def\s+([A-Za-z_]\w*)/;
const CLASS_DEFINITION = /^class\s+([A-Za-z_]\w*)/;
const DECORATOR = /^@/;
const NAME_SEPARATOR = ".";

/** A `def` or a `class` still open while the scan goes down the file. */
interface OpenBlock {
  indent: number;
  kind: "class" | "function";
  /** The index in the found list, for a listed function. */
  foundIndex: number | undefined;
  name: string;
}

/**
 * The functions of a Python file, named like the TypeScript listing names them: `name` for a function at module level
 * (also under an `if` or a `try`), `Class.method` for a method (`Outer.Inner.method` for a nested class), decorators
 * included in its range. A function or a class nested in a function is not listed, and a function defined again under
 * one name (an overload, a property setter) is one function spanning all of its definitions.
 */
export function listPythonFunctionRanges(source: string): TypeScriptFunction[] {
  const maskedLines = maskPython(source).split("\n");
  const sourceLines = source.split("\n");
  const found: TypeScriptFunction[] = [];
  const open: OpenBlock[] = [];

  for (const lineNumber of logicalLineNumbers(maskedLines)) {
    const text = maskedLines[lineNumber - 1] ?? "";
    const indent = text.length - text.trimStart().length;

    closeBlocks(found, open, indent, lastContentLineBefore(maskedLines, sourceLines, lineNumber));

    const block = openBlock(found, open, maskedLines, text.trim(), indent, lineNumber);

    if (block !== undefined) open.push(block);
  }

  closeBlocks(
    found,
    open,
    -1,
    lastContentLineBefore(maskedLines, sourceLines, maskedLines.length + 1),
  );

  return mergeSameNames(found);
}

/** The 1-based numbers of the lines that start a statement: not blank, not inside brackets, not after a `\`. */
function logicalLineNumbers(maskedLines: string[]): number[] {
  const numbers: number[] = [];
  let depth = 0;
  let continued = false;

  maskedLines.forEach((line, lineIndex) => {
    const startsStatement = depth === 0 && !continued && line.trim() !== "";

    if (startsStatement) numbers.push(lineIndex + 1);

    for (const character of line) {
      if ("([{".includes(character)) depth++;

      if (")]}".includes(character)) depth = Math.max(0, depth - 1);
    }

    continued = line.trimEnd().endsWith("\\");
  });

  return numbers;
}

function closeBlocks(
  found: TypeScriptFunction[],
  open: OpenBlock[],
  nextIndent: number,
  lastContentLine: number,
): void {
  while (open.length > 0 && (open.at(-1)?.indent ?? 0) >= nextIndent) {
    const closed = open.pop();
    const listed = closed?.foundIndex === undefined ? undefined : found[closed.foundIndex];

    if (listed !== undefined) listed.endLine = lastContentLine;
  }
}

function openBlock(
  found: TypeScriptFunction[],
  open: OpenBlock[],
  maskedLines: string[],
  statement: string,
  indent: number,
  lineNumber: number,
): OpenBlock | undefined {
  const functionName = DEFINITION.exec(statement)?.[1];
  const className = CLASS_DEFINITION.exec(statement)?.[1];

  if (className !== undefined)
    return { indent, kind: "class", foundIndex: undefined, name: className };

  if (functionName === undefined) return undefined;

  if (!open.every((block) => block.kind === "class")) {
    return { indent, kind: "function", foundIndex: undefined, name: functionName };
  }

  const name = [...open.map((block) => block.name), functionName].join(NAME_SEPARATOR);
  const startLine = firstDecoratorLine(maskedLines, indent, lineNumber);

  found.push({ name, startLine, endLine: lineNumber });

  return { indent, kind: "function", foundIndex: found.length - 1, name: functionName };
}

function firstDecoratorLine(maskedLines: string[], indent: number, definitionLine: number): number {
  let startLine = definitionLine;

  while (startLine > 1) {
    const previous = maskedLines[startLine - 2] ?? "";

    if (
      !DECORATOR.test(previous.trim()) ||
      previous.length - previous.trimStart().length !== indent
    )
      break;

    startLine--;
  }

  return startLine;
}

/** The last line before `beforeLine` with code or a string, so a trailing comment or blank line is not the end. */
function lastContentLineBefore(
  maskedLines: string[],
  sourceLines: string[],
  beforeLine: number,
): number {
  for (let line = beforeLine - 1; line >= 1; line--) {
    const original = (sourceLines[line - 1] ?? "").trim();
    const isComment = (maskedLines[line - 1] ?? "").trim() === "" && original.startsWith("#");

    if (original !== "" && !isComment) return line;
  }

  return 0;
}
