// The Cargo side of the stamp: in each of the two workspaces, the version every crate inherits and the version each
// seampact crate is required at. Line edits, not a TOML rewrite, so the manifests keep their comments. The lock files
// are left to `cargo update --workspace`, which touches the workspace's own crates only.
import { existsSync } from "node:fs";
import { join } from "node:path";
import { ReleaseError } from "./release-version.ts";
import { openedTomlTable } from "./toml-table.ts";
import { readRepositoryFile, type VersionEdit } from "./version-edit.ts";

/** The manifest of the compiler's workspace, and of the crates apps run. */
export const CARGO_WORKSPACES: readonly string[] = ["Cargo.toml", "rust/Cargo.toml"];

const PACKAGE_TABLE = "workspace.package";
const DEPENDENCIES_TABLE = "workspace.dependencies";

const PACKAGE_VERSION = /^(version\s*=\s*")([^"]*)(")/;
// The crate of a `seampact-*` line, or of a table of its own, which the stamp refuses.
const CRATE_LINE = /^\s*"?(seampact-[A-Za-z0-9_-]+)/;
const CRATE_TABLE = /^workspace\.dependencies\."?(seampact-[A-Za-z0-9_-]+)/;
const CRATE_PATH = /[{,]\s*path\s*=\s*"/;
const CRATE_VERSION = /([{,]\s*version\s*=\s*"=?)(\d[^"]*)(")/;

export function cargoVersionEdits(root: string, version: string): VersionEdit[] {
  return CARGO_WORKSPACES.map((file) => workspaceEdit(root, file, version));
}

function workspaceEdit(root: string, file: string, version: string): VersionEdit {
  if (!existsSync(join(root, file)))
    throw new ReleaseError(
      `${file} does not exist: the stamp writes the version of its crates there`,
    );

  const before = readRepositoryFile(root, file);
  const changes: string[] = [];
  let table = "";
  let packageVersionFound = false;
  let crateFound = false;

  const lines = before.split("\n").map((line) => {
    const opened = openedTomlTable(line);

    if (opened !== undefined) {
      table = opened;
      refuseCrateTable(file, table);

      return line;
    }

    if (table === PACKAGE_TABLE && PACKAGE_VERSION.test(line)) {
      packageVersionFound = true;

      return stampedLine(line, PACKAGE_VERSION, version, (written) =>
        changes.push(`version is "${written}", not "${version}"`),
      );
    }

    const crate = table === DEPENDENCIES_TABLE ? CRATE_LINE.exec(line)?.[1] : undefined;

    if (crate === undefined) return line;

    if (!(CRATE_PATH.test(line) && CRATE_VERSION.test(line))) throw unreadableCrate(file, crate);

    crateFound = true;

    return stampedLine(line, CRATE_VERSION, version, (written) =>
      changes.push(`${crate} is required at "${written}", not "${version}"`),
    );
  });

  if (!packageVersionFound)
    throw new ReleaseError(
      `${file} has no \`version\` line in [${PACKAGE_TABLE}]: give its crates their version there`,
    );

  if (!crateFound)
    throw new ReleaseError(
      `${file} has no seampact crate in [${DEPENDENCIES_TABLE}]: the stamp writes the version of each one there`,
    );

  return { file, before, after: lines.join("\n"), changes };
}

/** The line at the version; `onChange` takes the version it held when that is another one. */
function stampedLine(
  line: string,
  pattern: RegExp,
  version: string,
  onChange: (written: string) => void,
): string {
  return line.replace(pattern, (whole, opening: string, written: string, closing: string) => {
    if (written === version) return whole;

    onChange(written);

    return `${opening}${version}${closing}`;
  });
}

function refuseCrateTable(file: string, table: string): void {
  const crate = CRATE_TABLE.exec(table)?.[1];

  if (crate !== undefined) throw unreadableCrate(file, crate);
}

function unreadableCrate(file: string, crate: string): ReleaseError {
  return new ReleaseError(
    `${file}: the stamp cannot read the version of ${crate}: write it on one line of [${DEPENDENCIES_TABLE}], as ` +
      `${crate} = { path = "...", version = "=<version>" }`,
  );
}
