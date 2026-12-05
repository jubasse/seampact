/**
 * Blanks the comments and the string contents of a PHP, Python or Kotlin source: every character of them becomes a
 * space and every newline stays, so a keyword inside a string or a comment is never read as code and a line number
 * of the masked text is the line of the original.
 *
 * Out of scope: a quote nested inside the replacement field of a Python f-string.
 */

const NEWLINE = "\n";
const SPACE = " ";
const PHP_OPEN_TAG = /<\?(?:php\b|=)?/g;
const PHP_HEREDOC_OPEN = /<<<[ \t]*(["']?)([A-Za-z_]\w*)\1\r?\n/y;
const KOTLIN_TEMPLATE_OPEN = "${";

function blank(characters: string[], from: number, to: number): void {
  for (let index = from; index < to; index++) {
    if (characters[index] !== NEWLINE) characters[index] = SPACE;
  }
}

function endOfLine(source: string, from: number): number {
  const newline = source.indexOf(NEWLINE, from);

  return newline === -1 ? source.length : newline;
}

/** The index after the closing `quote` of a string opened at `start`, honouring backslash escapes. */
function endOfEscapedString(source: string, start: number, quote: string): number {
  let index = start + 1;

  while (index < source.length) {
    if (source[index] === "\\") index += 2;
    else if (source[index] === quote) return index + 1;
    else index++;
  }

  return source.length;
}

export function maskPython(source: string): string {
  const characters = source.split("");
  let index = 0;

  while (index < source.length) {
    const character = source[index];

    if (character === "#") {
      const end = endOfLine(source, index);

      blank(characters, index, end);
      index = end;
    } else if (character === '"' || character === "'") {
      const end = endOfPythonString(source, index, character);

      blank(characters, index, end);
      index = end;
    } else {
      index++;
    }
  }

  return characters.join("");
}

// A triple-quoted string (a docstring too) runs over lines; a single-quoted one stops at its line end.
function endOfPythonString(source: string, start: number, quote: string): number {
  const closing = source.startsWith(quote.repeat(3), start) ? quote.repeat(3) : quote;
  let index = start + closing.length;

  while (index < source.length) {
    if (source[index] === "\\") index += 2;
    else if (source.startsWith(closing, index)) return index + closing.length;
    else if (closing.length === 1 && source[index] === NEWLINE) return index;
    else index++;
  }

  return source.length;
}

export function maskPhp(source: string): string {
  const characters = source.split("");
  let index = 0;
  let insideCode = false;

  while (index < source.length) {
    if (!insideCode) {
      PHP_OPEN_TAG.lastIndex = index;

      const openTag = PHP_OPEN_TAG.exec(source);
      const codeStart = openTag === null ? source.length : openTag.index + openTag[0].length;

      blank(characters, index, codeStart);
      index = codeStart;
      insideCode = openTag !== null;

      continue;
    }

    if (source.startsWith("?>", index)) {
      blank(characters, index, index + 2);
      index += 2;
      insideCode = false;

      continue;
    }

    const end = endOfPhpSkippedText(source, index);

    if (end === index) {
      index++;

      continue;
    }

    blank(characters, index, end);
    index = end;
  }

  return characters.join("");
}

/** The index after the comment, string or heredoc starting at `index`, or `index` when it starts none. */
function endOfPhpSkippedText(source: string, index: number): number {
  const character = source[index];

  if (source.startsWith("//", index) || (character === "#" && source[index + 1] !== "[")) {
    return endOfPhpLineComment(source, index);
  }

  if (source.startsWith("/*", index)) {
    const closing = source.indexOf("*/", index + 2);

    return closing === -1 ? source.length : closing + 2;
  }

  if (character === "'") return endOfEscapedString(source, index, character);

  if (character === '"' || character === "`") return endOfPhpInterpolatedString(source, index);

  if (source.startsWith("<<<", index)) return endOfPhpHeredoc(source, index);

  return index;
}

// A line comment ends at the line end or at a closing tag, whichever comes first.
function endOfPhpLineComment(source: string, start: number): number {
  const closingTag = source.indexOf("?>", start);
  const lineEnd = endOfLine(source, start);

  return closingTag !== -1 && closingTag < lineEnd ? closingTag : lineEnd;
}

function endOfPhpHeredoc(source: string, start: number): number {
  PHP_HEREDOC_OPEN.lastIndex = start;

  const opening = PHP_HEREDOC_OPEN.exec(source);

  if (opening === null) return start;

  const identifier = opening[2] ?? "";
  const bodyStart = start + opening[0].length;
  const closing = new RegExp(`^[ \\t]*${identifier}\\b`, "m");
  const closingMatch = closing.exec(source.slice(bodyStart));

  return closingMatch === null
    ? source.length
    : bodyStart + closingMatch.index + closingMatch[0].length;
}

// `{$name["key"]}` inside a double-quoted string may hold quotes of its own.
function endOfPhpInterpolatedString(source: string, start: number): number {
  const quote = source[start] ?? '"';
  let index = start + 1;

  while (index < source.length) {
    if (source[index] === "\\") index += 2;
    else if (source[index] === quote) return index + 1;
    else if (source.startsWith("{$", index))
      index = endOfBracedExpression(source, index, endOfPhpString);
    else index++;
  }

  return source.length;
}

function endOfPhpString(source: string, start: number): number {
  const quote = source[start] ?? "'";

  return quote === "'"
    ? endOfEscapedString(source, start, quote)
    : endOfPhpInterpolatedString(source, start);
}

/** The index after the `}` that closes the `{` at `start`, strings inside it skipped by `endOfString`. */
function endOfBracedExpression(
  source: string,
  start: number,
  endOfString: (source: string, start: number) => number,
): number {
  let depth = 0;
  let index = start;

  while (index < source.length) {
    const character = source[index];

    if (character === '"' || character === "'") {
      index = endOfString(source, index);

      continue;
    }

    if (character === "{") depth++;

    if (character === "}") depth--;

    index++;

    if (depth === 0) return index;
  }

  return source.length;
}

export function maskKotlin(source: string): string {
  const characters = source.split("");
  let index = 0;

  while (index < source.length) {
    const end = endOfKotlinSkippedText(source, index);

    if (end === index) {
      index++;

      continue;
    }

    blank(characters, index, end);
    index = end;
  }

  return characters.join("");
}

function endOfKotlinSkippedText(source: string, index: number): number {
  if (source.startsWith("//", index)) return endOfLine(source, index);

  if (source.startsWith("/*", index)) return endOfKotlinBlockComment(source, index);

  if (source[index] === '"') return endOfKotlinString(source, index);

  if (source[index] === "'") return endOfKotlinCharacter(source, index);

  return index;
}

// Kotlin block comments nest.
function endOfKotlinBlockComment(source: string, start: number): number {
  let depth = 0;
  let index = start;

  while (index < source.length) {
    if (source.startsWith("/*", index)) {
      depth++;
      index += 2;
    } else if (source.startsWith("*/", index)) {
      depth--;
      index += 2;

      if (depth === 0) return index;
    } else {
      index++;
    }
  }

  return source.length;
}

function endOfKotlinCharacter(source: string, start: number): number {
  let index = source[start + 1] === "\\" ? start + 3 : start + 2;

  while (index < source.length && source[index] !== "'" && source[index] !== NEWLINE) index++;

  return index + 1;
}

function endOfKotlinString(source: string, start: number): number {
  const raw = source.startsWith('"""', start);
  let index = start + (raw ? 3 : 1);

  while (index < source.length) {
    if (!raw && source[index] === "\\") {
      index += 2;
    } else if (raw && source.startsWith('"""', index)) {
      index += 3;

      // The closing run of a raw string is its last three quotes.
      while (source[index] === '"') index++;

      return index;
    } else if (!raw && source[index] === '"') {
      return index + 1;
    } else if (source.startsWith(KOTLIN_TEMPLATE_OPEN, index)) {
      index = endOfBracedExpression(source, index + 1, endOfKotlinQuoted);
    } else {
      index++;
    }
  }

  return source.length;
}

function endOfKotlinQuoted(source: string, start: number): number {
  return source[start] === "'"
    ? endOfKotlinCharacter(source, start)
    : endOfKotlinString(source, start);
}
