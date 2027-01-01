// The Cargo side of the stamp: in each of the two workspaces, the version every crate inherits, the version each
// seampact crate is required at, and the version the lock holds each crate of the workspace at, so `cargo --locked`
// still accepts it. Line edits, not a TOML rewrite, so the files keep their comments.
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

const LOCK_ENTRY_HEADER = /^\[\[package\]\]$/gm;
// An entry without a `source` is a crate of the workspace; Cargo writes `source` right after the version.
const LOCK_ENTRY = /^(\[\[package\]\]\nname = "([^"]*)"\nversion = ")([^"]*)("\n)(source = )?/gm;

interface ManifestEdit {
  readonly edit: VersionEdit;
  /** The version the crates inherited before the edit. */
  readonly inheritedVersion: string;
}

export function cargoVersionEdits(root: string, version: string): VersionEdit[] {
  return CARGO_WORKSPACES.flatMap((file) => {
    const { edit, inheritedVersion } = manifestEdit(root, file, version);
    const lockFile = file.replace("Cargo.toml", "Cargo.lock");

    return [edit, lockEdit(root, lockFile, inheritedVersion, version)];
  });
}

function manifestEdit(root: string, file: string, version: string): ManifestEdit {
  if (!existsSync(join(root, file)))
    throw new ReleaseError(
      `${file} does not exist: the stamp writes the version of its crates there`,
    );

  const before = readRepositoryFile(root, file);
  const changes: string[] = [];
  let table = "";
  let inheritedVersion: string | undefined;
  const requiredCrates = new Set<string>();

  const lines = before.split("\n").map((line) => {
    const opened = openedTomlTable(line);

    if (opened !== undefined) {
      table = opened;
      refuseCrateTable(file, table);

      return line;
    }

    const packageVersion = table === PACKAGE_TABLE ? PACKAGE_VERSION.exec(line)?.[2] : undefined;

    if (packageVersion !== undefined) {
      if (inheritedVersion !== undefined) throw writtenTwice(file, `version in [${PACKAGE_TABLE}]`);

      inheritedVersion = packageVersion;

      return stampedLine(line, PACKAGE_VERSION, version, (written) =>
        changes.push(`version is "${written}", not "${version}"`),
      );
    }

    const crate = table === DEPENDENCIES_TABLE ? CRATE_LINE.exec(line)?.[1] : undefined;

    if (crate === undefined) return line;

    if (!(CRATE_PATH.test(line) && CRATE_VERSION.test(line))) throw unreadableCrate(file, crate);

    if (requiredCrates.has(crate)) throw writtenTwice(file, crate);

    requiredCrates.add(crate);

    return stampedLine(line, CRATE_VERSION, version, (written) =>
      changes.push(`${crate} is required at "${written}", not "${version}"`),
    );
  });

  if (inheritedVersion === undefined)
    throw new ReleaseError(
      `${file} has no \`version\` line in [${PACKAGE_TABLE}]: give its crates their version there`,
    );

  if (requiredCrates.size === 0)
    throw new ReleaseError(
      `${file} has no seampact crate in [${DEPENDENCIES_TABLE}]: the stamp writes the version of each one there`,
    );

  return { edit: { file, before, after: lines.join("\n"), changes }, inheritedVersion };
}

function lockEdit(
  root: string,
  file: string,
  inheritedVersion: string,
  version: string,
): VersionEdit {
  if (!existsSync(join(root, file)))
    throw new ReleaseError(
      `${file} does not exist: run \`cargo generate-lockfile\` beside its Cargo.toml`,
    );

  const before = readRepositoryFile(root, file);

  if (before.match(LOCK_ENTRY_HEADER)?.length !== before.match(LOCK_ENTRY)?.length)
    throw new ReleaseError(
      `${file}: the stamp cannot read every [[package]] entry: let Cargo write the file`,
    );

  const changes: string[] = [];
  let workspaceCrates = 0;

  const after = before.replace(
    LOCK_ENTRY,
    (entry, opening: string, crate: string, written: string, closing: string, source?: string) => {
      if (source !== undefined) return entry;

      workspaceCrates += 1;

      if (written === version) return entry;

      if (written !== inheritedVersion)
        throw new ReleaseError(
          `${file}: ${crate} is locked at "${written}", which is neither the workspace's "${inheritedVersion}" nor ` +
            `the release's "${version}": a crate of the workspace inherits its version ` +
            "(`version.workspace = true`); else run `cargo update --workspace` beside the file and stamp again",
        );

      changes.push(`${crate} is locked at "${written}", not "${version}"`);

      return `${opening}${version}${closing}`;
    },
  );

  if (workspaceCrates === 0)
    throw new ReleaseError(
      `${file} has no package of the workspace (no [[package]] without a \`source\`): run ` +
        "`cargo update --workspace` beside it",
    );

  return { file, before, after, changes };
}

function writtenTwice(file: string, line: string): ReleaseError {
  return new ReleaseError(`${file} spells ${line} twice or more: keep one`);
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
