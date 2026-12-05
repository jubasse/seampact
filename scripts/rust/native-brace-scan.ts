import { mergeSameNames } from "./native-function-ranges.ts";
import type { TypeScriptFunction } from "./trace.ts";

/** A word, a number or one punctuation mark of a masked source, with its 1-based line. */
export interface Token {
  text: string;
  line: number;
}

/** Where the body of a function is: a block opened by the `{` at `index`, an expression ending at a token, or none. */
export type FunctionBody =
  | { kind: "block"; index: number }
  | { kind: "expression"; endIndex: number }
  | { kind: "none" };

/** What a language's reader finds at a token: a type, a namespace block or a function. */
export type Declaration =
  | { kind: "type"; segment: string; bodyIndex: number | undefined }
  | { kind: "namespace"; bodyIndex: number | undefined }
  | {
      kind: "function";
      /** The receiver type of a Kotlin extension function, otherwise empty. */
      qualifier: string;
      name: string;
      startIndex: number;
      body: FunctionBody;
    };

type BlockDeclaration = Exclude<Declaration, { kind: "function" }>;
type FunctionDeclaration = Extract<Declaration, { kind: "function" }>;

/** Reads the declaration that starts at `tokens[index]`, or nothing when no declaration starts there. */
export type DeclarationReader = (tokens: Token[], index: number) => Declaration | undefined;

type Context =
  | { kind: "type"; segment: string }
  | { kind: "namespace" }
  | { kind: "function"; foundIndex: number }
  | { kind: "block" };

const TOKEN_PATTERN = /`[^`\n]*`|[\p{L}_$][\p{L}\p{N}_$]*|\d[\w.]*|->|::|\S/gu;
const OPEN_BRACE = "{";
const CLOSE_BRACE = "}";
const BLOCK_CONTEXT: Context = { kind: "block" };
const NAME_SEPARATOR = ".";

export function tokenize(maskedSource: string): Token[] {
  const tokens: Token[] = [];
  let line = 1;
  let cursor = 0;

  for (const match of maskedSource.matchAll(TOKEN_PATTERN)) {
    for (; cursor < match.index; cursor++) {
      if (maskedSource[cursor] === "\n") line++;
    }

    tokens.push({ text: match[0], line });
  }

  return tokens;
}

export function textAt(tokens: Token[], index: number): string {
  return tokens[index]?.text ?? "";
}

/** The index of the `)` that closes the `(` at `openIndex`, or the last index when none does. */
export function indexOfClosingParenthesis(tokens: Token[], openIndex: number): number {
  let depth = 0;

  for (let index = openIndex; index < tokens.length; index++) {
    const text = textAt(tokens, index);

    if (text === "(") depth++;

    if (text === ")") depth--;

    if (depth === 0) return index;
  }

  return tokens.length - 1;
}

/** Walks the declarations of a masked source and lists the functions that sit at the top level or in a type. */
export function scanBraceFunctions(
  tokens: Token[],
  readDeclaration: DeclarationReader,
): TypeScriptFunction[] {
  const found: TypeScriptFunction[] = [];
  const stack: Context[] = [];
  const plannedContexts = new Map<number, Context>();
  let index = 0;

  while (index < tokens.length) {
    const token = tokens[index];
    const declaration = token === undefined ? undefined : readDeclaration(tokens, index);

    if (token?.text === OPEN_BRACE) stack.push(plannedContexts.get(index) ?? BLOCK_CONTEXT);

    if (token?.text === CLOSE_BRACE) closeContext(found, stack.pop(), token.line);

    if (declaration?.kind === "function") {
      index = startFunction(tokens, found, stack, plannedContexts, declaration, index);

      continue;
    }

    if (declaration !== undefined && declaration.bodyIndex !== undefined) {
      plannedContexts.set(declaration.bodyIndex, contextOfBlockDeclaration(declaration));
    }

    index++;
  }

  return mergeSameNames(found);
}

function contextOfBlockDeclaration(declaration: BlockDeclaration): Context {
  return declaration.kind === "type"
    ? { kind: "type", segment: declaration.segment }
    : { kind: "namespace" };
}

function closeContext(
  found: TypeScriptFunction[],
  context: Context | undefined,
  line: number,
): void {
  if (context?.kind !== "function") return;

  const closed = found[context.foundIndex];

  if (closed !== undefined) closed.endLine = line;
}

/** Lists the function when it is not nested in another function or block; returns the index to resume at. */
function startFunction(
  tokens: Token[],
  found: TypeScriptFunction[],
  stack: Context[],
  plannedContexts: Map<number, Context>,
  declaration: FunctionDeclaration,
  index: number,
): number {
  const startLine = tokens[declaration.startIndex]?.line ?? 0;
  const isListed = declaration.body.kind !== "none" && stack.every(isTypeOrNamespace);

  if (!isListed) return index + 1;

  const owners = stack.flatMap((context) =>
    context.kind === "type" && context.segment !== "" ? [context.segment] : [],
  );
  const name = [...owners, declaration.qualifier, declaration.name]
    .filter((part) => part !== "")
    .join(NAME_SEPARATOR);
  const foundIndex = found.length;

  if (declaration.body.kind === "block") {
    found.push({ name, startLine, endLine: startLine });
    plannedContexts.set(declaration.body.index, { kind: "function", foundIndex });

    return index + 1;
  }

  // An expression body holds no declaration worth listing: resume after it.
  const endIndex = declaration.body.kind === "expression" ? declaration.body.endIndex : index;

  found.push({ name, startLine, endLine: tokens[endIndex]?.line ?? startLine });

  return endIndex + 1;
}

function isTypeOrNamespace(context: Context): boolean {
  return context.kind === "type" || context.kind === "namespace";
}
