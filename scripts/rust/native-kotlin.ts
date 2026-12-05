import {
  type Declaration,
  type DeclarationReader,
  type FunctionBody,
  indexOfClosingParenthesis,
  scanBraceFunctions,
  type Token,
  textAt,
  tokenize,
} from "./native-brace-scan.ts";
import { maskKotlin } from "./native-source-mask.ts";
import type { TypeScriptFunction } from "./trace.ts";

const TYPE_KEYWORDS = new Set(["class", "interface", "object"]);
const MODIFIERS = new Set([
  "public",
  "protected",
  "private",
  "internal",
  "override",
  "open",
  "abstract",
  "final",
  "suspend",
  "inline",
  "operator",
  "infix",
  "tailrec",
  "external",
  "actual",
  "expect",
]);
const IDENTIFIER = /^[\p{L}_`]/u;
const CONSTRUCTOR_NAME = "constructor";
// A header goes on over a line break after one of these, or before one of the others.
const HEADER_CONTINUES_AFTER = new Set([",", ":", "where", "&"]);
const HEADER_CONTINUES_BEFORE = new Set([":", "{", "=", "where"]);
// An expression body goes on over a line break after one of these, or before one of the others.
const EXPRESSION_CONTINUES_AFTER = new Set([
  "=",
  "+",
  "-",
  "*",
  "/",
  "%",
  "&",
  "|",
  ",",
  ".",
  ":",
  "?",
  "->",
]);
const EXPRESSION_CONTINUES_BEFORE = new Set([
  ".",
  "?",
  "&",
  "|",
  "+",
  "-",
  "*",
  "/",
  "%",
  ":",
  "=",
  "as",
  "is",
  "in",
  "else",
  "catch",
  "finally",
]);
const CLOSERS = new Set([")", "]", "}"]);
const OPENERS = new Set(["(", "[", "{"]);

/**
 * The functions of a Kotlin file, named like the TypeScript listing names them: `name` for a top-level function,
 * `Owner.name` for a member of a class, interface or object (`Outer.Inner.name` for a nested one; a companion object
 * adds no segment), `Receiver.name` for an extension function, `Owner.constructor` for a secondary constructor. A
 * function without a body (abstract, in an interface) is not listed; neither are a local function, an anonymous
 * function, a primary constructor, an `init` block and a property accessor. The end of an expression-bodied function
 * is found by reading the expression up to a line break that does not continue it.
 */
export function listKotlinFunctionRanges(source: string): TypeScriptFunction[] {
  return scanBraceFunctions(tokenize(maskKotlin(source)), readKotlinDeclaration);
}

const readKotlinDeclaration: DeclarationReader = (tokens, index) => {
  const text = textAt(tokens, index);

  if (textAt(tokens, index - 1) === "::") return undefined;

  if (text === "fun") return readFunction(tokens, index);

  if (text === CONSTRUCTOR_NAME) return readSecondaryConstructor(tokens, index);

  if (TYPE_KEYWORDS.has(text)) return readType(tokens, index);

  return undefined;
};

function readFunction(tokens: Token[], index: number): Declaration | undefined {
  // `fun interface Name` declares an interface; the `interface` token is read next.
  if (textAt(tokens, index + 1) === "interface") return undefined;

  const headerStart = indexAfterTypeParameters(tokens, index + 1);
  let parenthesisIndex = headerStart;

  while (textAt(tokens, parenthesisIndex) !== "(") {
    if (["{", "=", ";", ""].includes(textAt(tokens, parenthesisIndex))) return undefined;

    parenthesisIndex++;
  }

  const path = qualifiedNameParts(tokens.slice(headerStart, parenthesisIndex));
  const name = path.at(-1);

  // An anonymous function, `fun (x: Int) {}`, has no name.
  if (name === undefined) return undefined;

  return {
    kind: "function",
    qualifier: path.slice(0, -1).join("."),
    name,
    startIndex: indexAfterModifiers(tokens, index),
    body: readBody(tokens, indexOfClosingParenthesis(tokens, parenthesisIndex) + 1),
  };
}

function readSecondaryConstructor(tokens: Token[], index: number): Declaration | undefined {
  if (textAt(tokens, index + 1) !== "(") return undefined;

  return {
    kind: "function",
    qualifier: "",
    name: CONSTRUCTOR_NAME,
    startIndex: indexAfterModifiers(tokens, index),
    body: readBody(tokens, indexOfClosingParenthesis(tokens, index + 1) + 1),
  };
}

function indexAfterTypeParameters(tokens: Token[], from: number): number {
  if (textAt(tokens, from) !== "<") return from;

  let depth = 0;

  for (let index = from; index < tokens.length; index++) {
    if (textAt(tokens, index) === "<") depth++;

    if (textAt(tokens, index) === ">") depth--;

    if (depth === 0) return index + 1;
  }

  return from;
}

// `List<T>.map` is the parts `List` and `map`: the type arguments of a receiver are dropped.
function qualifiedNameParts(headerTokens: Token[]): string[] {
  const parts: string[] = [];
  let depth = 0;

  for (const { text } of headerTokens) {
    if (text === "<") depth++;
    else if (text === ">") depth--;
    else if (depth === 0 && text !== ".") parts.push(text.replaceAll("`", ""));
  }

  return parts;
}

function indexAfterModifiers(tokens: Token[], functionIndex: number): number {
  let startIndex = functionIndex;

  while (MODIFIERS.has(textAt(tokens, startIndex - 1))) startIndex--;

  return startIndex;
}

function readType(tokens: Token[], index: number): Declaration | undefined {
  const text = textAt(tokens, index);
  const isCompanion = text === "object" && textAt(tokens, index - 1) === "companion";
  const name = textAt(tokens, index + 1);
  const hasName = IDENTIFIER.test(name);

  // `object : Base {` is an anonymous object; a bare `companion object {` adds no segment.
  if (!hasName && !isCompanion) return undefined;

  const body = readBody(tokens, index + 1);

  return {
    kind: "type",
    segment: hasName ? name.replaceAll("`", "") : "",
    bodyIndex: body.kind === "block" ? body.index : undefined,
  };
}

/** The body after the parameters of a function or the name of a type: a block, an `=` expression, or none. */
function readBody(tokens: Token[], from: number): FunctionBody {
  let depth = 0;

  for (let index = from; index < tokens.length; index++) {
    const text = textAt(tokens, index);

    if (text === "(" || text === "<") depth++;

    if (text === ")" || text === ">") depth--;

    if (depth <= 0 && text === "{") return { kind: "block", index };

    if (depth <= 0 && text === "=") return readExpressionBody(tokens, index + 1);

    if (endsHeader(tokens, index, depth)) return { kind: "none" };
  }

  return { kind: "none" };
}

function endsHeader(tokens: Token[], index: number, depth: number): boolean {
  const current = tokens[index];
  const next = tokens[index + 1];

  if (current === undefined || next === undefined) return true;

  if (depth > 0 || next.line === current.line) return false;

  return !HEADER_CONTINUES_AFTER.has(current.text) && !HEADER_CONTINUES_BEFORE.has(next.text);
}

function readExpressionBody(tokens: Token[], from: number): FunctionBody {
  let depth = 0;

  for (let index = from; index < tokens.length; index++) {
    const current = tokens[index];
    const next = tokens[index + 1];

    if (current === undefined) break;

    if (OPENERS.has(current.text)) depth++;

    // A closer at depth 0 belongs to the enclosing construct: the expression ended before it.
    if (CLOSERS.has(current.text) && depth === 0)
      return { kind: "expression", endIndex: index - 1 };

    if (CLOSERS.has(current.text)) depth--;

    if (next === undefined) return { kind: "expression", endIndex: index };

    if (depth === 0 && next.line > current.line && !expressionContinues(current, next)) {
      return { kind: "expression", endIndex: index };
    }
  }

  return { kind: "none" };
}

function expressionContinues(current: Token, next: Token): boolean {
  return EXPRESSION_CONTINUES_AFTER.has(current.text) || EXPRESSION_CONTINUES_BEFORE.has(next.text);
}
