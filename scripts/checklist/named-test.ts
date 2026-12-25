/** How a language declares a test, so a proof cannot name one that its file does not hold. */
const DECLARATIONS: Readonly<Record<string, (name: string) => string>> = {
  rs: (name) => `\\bfn ${name}\\b`,
  php: (name) => `\\bfunction ${name}\\(`,
  py: (name) => `\\bdef ${name}\\(`,
  kt: (name) => `\\bfun \`?${name}\`?\\(`,
  java: (name) => `\\bvoid ${name}\\(`,
};

/** Recorded outputs: the name is a code or a member the file holds. */
const RECORDED_OUTPUTS: ReadonlySet<string> = new Set(["json", "yaml"]);

const escaped = (text: string): string => text.replaceAll(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * Whether the file holds the named test. TypeScript and browser test titles are composed at run time
 * (describe, it.each), so their files are not checked.
 */
export function holdsNamedTest(path: string, source: () => string, name: string): boolean {
  const extension = path.slice(path.lastIndexOf(".") + 1);

  if (RECORDED_OUTPUTS.has(extension)) return source().includes(name);

  const declaration = DECLARATIONS[extension];

  if (declaration === undefined) return true;

  return new RegExp(declaration(escaped(name))).test(source());
}
