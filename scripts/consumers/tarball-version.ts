import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// The root directory of a packed tarball, as `pnpm pack` writes it.
const PACKAGE_DIRECTORY = "package";
const MANIFEST_FILE = "package.json";
const DEPENDENCY_FIELDS = ["dependencies", "peerDependencies", "optionalDependencies"] as const;

// The server runtime also writes its version in a constant, which its boot check compares generated code with.
const RUNTIME_WITH_VERSION_CONSTANT = "@seampact/server-runtime";
const VERSION_CONSTANT_FILES = [
  "dist/esm/version.js",
  "dist/esm/version.d.ts",
  "dist/cjs/version.js",
  "dist/cjs/version.d.ts",
];
const VERSION_CONSTANT = /(SERVER_RUNTIME_VERSION = ")[^"]*(";)/;

interface PackedManifest {
  version: string;
  dependencies?: Record<string, string>;
  peerDependencies?: Record<string, string>;
  optionalDependencies?: Record<string, string>;
}

/**
 * Rewrites the tarballs of `packageNames` to declare `version`, and their dependencies on each other with it,
 * answering every tarball file name by package name. The repository's own manifests are not touched.
 */
export function atVersion(
  destination: string,
  tarballs: ReadonlyMap<string, string>,
  packageNames: ReadonlySet<string>,
  version: string,
): Map<string, string> {
  return new Map(
    [...tarballs].map(([name, file]) => [
      name,
      packageNames.has(name) ? repack({ destination, file, name, packageNames, version }) : file,
    ]),
  );
}

interface Repack {
  readonly destination: string;
  readonly file: string;
  readonly name: string;
  readonly packageNames: ReadonlySet<string>;
  readonly version: string;
}

function repack({ destination, file, name, packageNames, version }: Repack): string {
  const work = mkdtempSync(join(tmpdir(), "seampact-repack-"));

  try {
    execFileSync("tar", ["-xzf", join(destination, file), "-C", work]);

    const manifestFile = join(work, PACKAGE_DIRECTORY, MANIFEST_FILE);
    const manifest: PackedManifest = JSON.parse(readFileSync(manifestFile, "utf8"));
    const repacked = file.replace(`-${manifest.version}.tgz`, `-${version}.tgz`);

    manifest.version = version;

    for (const field of DEPENDENCY_FIELDS) {
      const dependencies = manifest[field];

      for (const dependency of Object.keys(dependencies ?? {})) {
        if (dependencies !== undefined && packageNames.has(dependency)) {
          dependencies[dependency] = version;
        }
      }
    }

    if (name === RUNTIME_WITH_VERSION_CONSTANT) {
      writeVersionConstant(join(work, PACKAGE_DIRECTORY), version);
    }

    writeFileSync(manifestFile, `${JSON.stringify(manifest, null, 2)}\n`);
    rmSync(join(destination, file));
    execFileSync("tar", ["-czf", join(destination, repacked), "-C", work, PACKAGE_DIRECTORY]);

    return repacked;
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

function writeVersionConstant(packageDirectory: string, version: string): void {
  for (const file of VERSION_CONSTANT_FILES) {
    const path = join(packageDirectory, file);
    const source = readFileSync(path, "utf8");

    if (!VERSION_CONSTANT.test(source)) {
      throw new Error(
        `consumers: ${RUNTIME_WITH_VERSION_CONSTANT} declares no SERVER_RUNTIME_VERSION in ${file}; name the files that hold it in tarball-version.ts.`,
      );
    }

    writeFileSync(path, source.replace(VERSION_CONSTANT, `$1${version}$2`));
  }
}
