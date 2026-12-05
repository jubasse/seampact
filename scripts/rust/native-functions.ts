import { listKotlinFunctionRanges } from "./native-kotlin.ts";
import { listPhpFunctionRanges } from "./native-php.ts";
import { listPythonFunctionRanges } from "./native-python.ts";
import type { TypeScriptFunction } from "./trace.ts";

const LISTERS: ReadonlyMap<string, (source: string) => TypeScriptFunction[]> = new Map([
  [".php", listPhpFunctionRanges],
  [".py", listPythonFunctionRanges],
  [".kt", listKotlinFunctionRanges],
]);

/**
 * The functions of a PHP, Python or Kotlin file with the lines of each, named like the TypeScript listing names them
 * (`name`, `Owner.member`); `undefined` for any other extension, which is read as TypeScript.
 */
export function listNativeFunctionRanges(
  fileName: string,
  source: string,
): TypeScriptFunction[] | undefined {
  const extension = fileName.slice(fileName.lastIndexOf("."));

  return LISTERS.get(extension)?.(source);
}
