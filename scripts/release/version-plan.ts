// Every version edit of a release, across npm, changesets, Cargo (manifests and locks), Go, the packs, the runtime
// constants, the JVM, Python, the generator version of the committed goldens and the install snippets of the docs.
// Composer needs none: sibling constraints are `self.version`, and the mirror tag gives the version. The stamp writes
// these edits; the version check fails on any.
import { cargoVersionEdits } from "./cargo-versions.ts";
import { changesetAccessEdit } from "./changeset-access.ts";
import { docsVersionEdits } from "./docs-versions.ts";
import { generatedVersionEdits } from "./generated-versions.ts";
import { goVersionEdit } from "./go-versions.ts";
import { jvmVersionEdits } from "./jvm-versions.ts";
import { npmVersionEdits } from "./npm-versions.ts";
import { packVersionEdits } from "./pack-versions.ts";
import { pythonVersionEdits } from "./python-versions.ts";
import { runtimeVersionEdits } from "./runtime-versions.ts";
import type { VersionEdit } from "./version-edit.ts";

export function releaseVersionEdits(root: string, version: string): VersionEdit[] {
  return [
    ...npmVersionEdits(root, version),
    changesetAccessEdit(root),
    ...cargoVersionEdits(root, version),
    goVersionEdit(root, version),
    ...versionFileEdits(root, version),
  ];
}

/**
 * The version fields the package rules hold to the version of the npm packages. The rules read the npm manifests and
 * the changesets config themselves; the crates and the Go module are at a version of their own until the first stamp
 * that writes them.
 */
export function versionFileEdits(root: string, version: string): VersionEdit[] {
  return [
    ...packVersionEdits(root, version),
    ...runtimeVersionEdits(root, version),
    ...jvmVersionEdits(root, version),
    ...pythonVersionEdits(root, version),
    ...generatedVersionEdits(root, version),
    ...docsVersionEdits(root, version),
  ];
}

/** One line per change, `<file>: <change>`, for the files not at the version yet. */
export function pendingVersionChanges(edits: readonly VersionEdit[]): string[] {
  return edits.flatMap((edit) => edit.changes.map((change) => `${edit.file}: ${change}`));
}
