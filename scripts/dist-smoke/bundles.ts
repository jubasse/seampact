import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { REPO_ROOT } from "../shared/repo-root.ts";
import { runSeampact } from "./cli-process.ts";

// The bundles the channels serve: the reference contract's bundle as a directory, an npm package and a tarball,
// and a tampered copy of each with one source byte changed under an untouched manifest.

export const REFERENCE_WORKSPACE = join(REPO_ROOT, "fixtures/reference");
export const SMOKE_PACKAGE = "tasks-contract";
export const SMOKE_TAMPERED_PACKAGE = "tasks-contract-tampered";
export const SMOKE_VERSION = "1.0.0";
/** The bundle file the tampered copies change. */
export const SMOKE_TAMPERED_FILE = "sources/workspace.yaml";

const MANIFEST_FILE = "seampact-bundle.json";
const NPM_PACKAGE_MANIFEST = "package.json";

export interface SmokeBundles {
  readonly integrity: string;
  readonly directory: string;
  readonly tamperedDirectory: string;
  readonly npmPackage: string;
  readonly tamperedNpmPackage: string;
  readonly tarball: Uint8Array;
  readonly tamperedTarball: Uint8Array;
}

const PRINTED_INTEGRITY = /integrity: (sha256-[A-Za-z0-9+/]+=*)/u;

// `seampact bundle` bundles the source of an app's config, so the harness writes one naming the reference contract.
function writeBundleConfig(app: string): void {
  mkdirSync(app, { recursive: true });
  writeFileSync(
    join(app, "seampact.config.yaml"),
    `sources:
  contract: { path: ${JSON.stringify(REFERENCE_WORKSPACE)} }
targets:
  - { id: tasks, use: ts, api: tasks }
`,
  );
}

// One output form of the reference bundle, such as `--tarball <file>`; returns the bundle's integrity.
async function writeBundle(app: string, output: readonly string[]): Promise<string> {
  const contract = ["--name", SMOKE_PACKAGE, "--version", SMOKE_VERSION];
  const run = await runSeampact(["bundle", ...output, ...contract], app, {});
  const integrity = PRINTED_INTEGRITY.exec(run.stdout)?.[1];

  if (run.exitCode !== 0 || integrity === undefined) {
    throw new Error(`seampact bundle ${output.join(" ")} failed:\n${run.stdout}${run.stderr}`);
  }

  return integrity;
}

/** Writes every bundle form under `work`. */
export async function writeSmokeBundles(work: string): Promise<SmokeBundles> {
  const app = join(work, "app");
  const directory = join(work, "bundle");
  const npmPackage = join(work, "npm", SMOKE_PACKAGE);
  const tarballFile = join(work, "bundle.tgz");
  const tamperedTarballFile = join(work, "bundle-tampered.tgz");

  writeBundleConfig(app);

  const integrity = await writeBundle(app, ["--out", directory]);

  await writeBundle(app, ["--npm-package", npmPackage]);
  await writeBundle(app, ["--tarball", tarballFile]);

  const tamperedDirectory = join(work, "bundle-tampered");
  const tamperedNpmPackage = join(work, "npm", SMOKE_TAMPERED_PACKAGE);

  cpSync(directory, tamperedDirectory, { recursive: true });
  tamperFile(tamperedDirectory);
  cpSync(npmPackage, tamperedNpmPackage, { recursive: true });
  tamperFile(tamperedNpmPackage);
  renameNpmPackage(tamperedNpmPackage, SMOKE_TAMPERED_PACKAGE);
  writeTarball(tamperedDirectory, tamperedTarballFile);

  return {
    integrity,
    directory,
    tamperedDirectory,
    npmPackage,
    tamperedNpmPackage,
    tarball: new Uint8Array(readFileSync(tarballFile)),
    tamperedTarball: new Uint8Array(readFileSync(tamperedTarballFile)),
  };
}

// Flips the low bit of the file's first byte: same size, another SHA-256.
export function tamperFile(bundleDirectory: string): void {
  const file = join(bundleDirectory, ...SMOKE_TAMPERED_FILE.split("/"));
  const bytes = readFileSync(file);

  bytes[0] = (bytes[0] ?? 0) ^ 1;
  writeFileSync(file, bytes);
}

function renameNpmPackage(directory: string, name: string): void {
  const file = join(directory, NPM_PACKAGE_MANIFEST);
  const manifest: unknown = JSON.parse(readFileSync(file, "utf8"));

  writeFileSync(file, `${JSON.stringify({ ...Object(manifest), name }, null, 2)}\n`);
}

// The directory's manifest and listed files, as a bundle's tarball holds them. `seampact bundle` cannot write a
// tampered one: it computes the manifest from the sources.
function writeTarball(directory: string, tarball: string): void {
  const manifest: unknown = JSON.parse(readFileSync(join(directory, MANIFEST_FILE), "utf8"));
  const listed: unknown = Reflect.get(Object(manifest), "files");

  if (!Array.isArray(listed)) throw new Error(`${directory}: the manifest lists no files`);

  const paths = listed.map((entry) => {
    const path: unknown = Reflect.get(Object(entry), "path");

    if (typeof path !== "string")
      throw new Error(`${directory}: a manifest file entry has no path`);

    return path;
  });

  execFileSync("tar", [
    "--format=ustar",
    "-czf",
    tarball,
    "-C",
    directory,
    MANIFEST_FILE,
    ...paths,
  ]);
}
