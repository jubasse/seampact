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
import { maskPhp } from "./native-source-mask.ts";
import type { TypeScriptFunction } from "./trace.ts";

const TYPE_KEYWORDS = new Set(["class", "interface", "trait", "enum"]);
const MEMBER_ACCESS = new Set(["->", "::"]);
const MODIFIERS = new Set([
  "public",
  "protected",
  "private",
  "static",
  "abstract",
  "final",
  "readonly",
]);
const IDENTIFIER = /^[\p{L}_]/u;

/**
 * The functions of a PHP file, named like the TypeScript listing names them: `name` for a function declared at the
 * top level or in a `namespace`, `Class.method` for a method of a class, interface, trait or enum (`Outer.Inner.method`
 * for a nested one). A method without a body (abstract, in an interface) is not listed; a closure, an arrow
 * function and a function declared inside another function, a condition or a block are not listed either.
 */
export function listPhpFunctionRanges(source: string): TypeScriptFunction[] {
  return scanBraceFunctions(tokenize(maskPhp(source)), readPhpDeclaration);
}

const readPhpDeclaration: DeclarationReader = (tokens, index) => {
  const text = textAt(tokens, index);

  if (MEMBER_ACCESS.has(textAt(tokens, index - 1))) return undefined;

  if (text === "function") return readFunction(tokens, index);

  if (TYPE_KEYWORDS.has(text)) return readType(tokens, index);

  if (text === "namespace") return readNamespace(tokens, index);

  return undefined;
};

function readFunction(tokens: Token[], index: number): Declaration | undefined {
  const nameIndex = textAt(tokens, index + 1) === "&" ? index + 2 : index + 1;
  const name = textAt(tokens, nameIndex);

  // A closure has no name; `use function Foo\bar;` has no parenthesis after it.
  if (!IDENTIFIER.test(name) || textAt(tokens, nameIndex + 1) !== "(") return undefined;

  const afterParameters = indexOfClosingParenthesis(tokens, nameIndex + 1) + 1;

  return {
    kind: "function",
    qualifier: "",
    name,
    startIndex: indexAfterModifiers(tokens, index),
    body: readBody(tokens, afterParameters),
  };
}

function indexAfterModifiers(tokens: Token[], functionIndex: number): number {
  let startIndex = functionIndex;

  while (MODIFIERS.has(textAt(tokens, startIndex - 1))) startIndex--;

  return startIndex;
}

function readType(tokens: Token[], index: number): Declaration | undefined {
  const name = textAt(tokens, index + 1);

  // `new class extends Foo {` is an anonymous class.
  if (!IDENTIFIER.test(name) || textAt(tokens, index - 1) === "new") return undefined;

  const body = readBody(tokens, index + 2);

  return { kind: "type", segment: name, bodyIndex: body.kind === "block" ? body.index : undefined };
}

function readNamespace(tokens: Token[], index: number): Declaration | undefined {
  // `namespace\foo()` names a function of the current namespace.
  if (textAt(tokens, index + 1) === "\\") return undefined;

  const body = readBody(tokens, index + 1);

  return { kind: "namespace", bodyIndex: body.kind === "block" ? body.index : undefined };
}

// The body is the first `{` before a `;`; a method of an interface or an abstract one has the `;`.
function readBody(tokens: Token[], from: number): FunctionBody {
  for (let index = from; index < tokens.length; index++) {
    const text = textAt(tokens, index);

    if (text === "{") return { kind: "block", index };

    if (text === ";") return { kind: "none" };
  }

  return { kind: "none" };
}
