import { existsSync, mkdirSync, readdirSync, symlinkSync } from "node:fs";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";

// The 1.x first-party target packages (`packages/targets/codegen-*`), linked into a family case's root as installed
// `@seampact/codegen-*` packages, so a case's config names the 1.x `use` string and the TypeScript CLI resolves it.
// The links sit under the 1.x names: a short id such as `zod` would shadow the real package the compatibility check
// reads from `node_modules`.

const TARGETS_ROOT = fileURLToPath(new URL("../../packages/targets", import.meta.url));
const PACKAGE_DIRECTORY_PREFIX = "codegen-";
const PACKAGE_SCOPE = "@seampact";

/** The directory-name prefix of a family case (`fixtures/cli/family-<id>-<variant>`). */
export const FAMILY_CASE_PREFIX = "family-";

export const isFamilyCase = (caseDirectory: string): boolean =>
  basename(caseDirectory).startsWith(FAMILY_CASE_PREFIX);

function targetDirectories(): string[] {
  return readdirSync(TARGETS_ROOT, { withFileTypes: true })
    .filter((entry) => entry.isDirectory() && entry.name.startsWith(PACKAGE_DIRECTORY_PREFIX))
    .map((entry) => entry.name)
    .sort();
}

/**
 * Links each first-party target into `<root>/node_modules/@seampact/<directory>`, leaving a package the case's tree
 * already holds alone, and returns the root-relative paths it linked.
 */
export function linkFirstPartyTargets(root: string): string[] {
  const linked: string[] = [];

  for (const directory of targetDirectories()) {
    const link = join(root, "node_modules", PACKAGE_SCOPE, directory);

    if (existsSync(link)) continue;

    mkdirSync(join(root, "node_modules", PACKAGE_SCOPE), { recursive: true });
    symlinkSync(join(TARGETS_ROOT, directory), link, "dir");
    linked.push(`node_modules/${PACKAGE_SCOPE}/${directory}`);
  }

  return linked;
}
