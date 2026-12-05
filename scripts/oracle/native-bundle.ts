import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { CONTRACT_DIRECTORY } from "./family-cases.ts";
import { REPO_ROOT } from "./fixtures.ts";
import { runChecked } from "./native-run-command.ts";

// What the native runtimes read their contract from: a bundle of the case's contract, built by the TypeScript compiler
// and committed to a local git repository, as the consumers of `scripts/consumers/` do, so no runtime needs Node.

const BUNDLE_NAME = "@seampact/reference";
const BUNDLE_VERSION = "1.0.0";
const BUNDLE_TAG = `v${BUNDLE_VERSION}`;
const BUNDLE_DIRECTORY = "bundle";
const INTEGRITY_PREFIX = "integrity: ";
const CLI_ENTRY = join(REPO_ROOT, "packages/core/cli/src/bin.ts");
const REGISTER_ENTRY = join(REPO_ROOT, "scripts/ir-models/register.ts");

// A fixed identity and date, so the repository's commit is the same on every run.
const GIT_IDENTITY = {
  GIT_AUTHOR_NAME: "seampact",
  GIT_AUTHOR_EMAIL: "seampact@localhost",
  GIT_COMMITTER_NAME: "seampact",
  GIT_COMMITTER_EMAIL: "seampact@localhost",
  GIT_AUTHOR_DATE: "2026-01-01T00:00:00Z",
  GIT_COMMITTER_DATE: "2026-01-01T00:00:00Z",
};

/** A contract bundled and committed: the config lines that name it as a source. */
export interface BundledContract {
  /** The YAML lines of the `contract` source, indented as the config's `sources` members. */
  sourceLines: string[];
}

/**
 * Bundles `contractDirectory` into a git repository under `directory` (replaced), tagged `v1.0.0`, and returns the source
 * lines that read it with its integrity pin.
 */
export function bundleContract(contractDirectory: string, directory: string): BundledContract {
  const sources = join(directory, "sources");
  const bundle = join(directory, "repository", BUNDLE_DIRECTORY);
  const repository = join(directory, "repository");

  rmSync(directory, { recursive: true, force: true });
  mkdirSync(sources, { recursive: true });
  cpSync(contractDirectory, join(sources, CONTRACT_DIRECTORY), { recursive: true });
  writeFileSync(
    join(sources, "seampact.config.yaml"),
    `openapi: none\nsources:\n  ${CONTRACT_DIRECTORY}: { path: ${CONTRACT_DIRECTORY} }\n`,
  );

  const output = runChecked(
    process.execPath,
    [
      "--experimental-transform-types",
      "--no-warnings",
      "--import",
      REGISTER_ENTRY,
      CLI_ENTRY,
      "bundle",
      "--out",
      bundle,
      "--name",
      BUNDLE_NAME,
      "--version",
      BUNDLE_VERSION,
    ],
    { cwd: sources },
  );
  const integrity = output
    .split("\n")
    .find((line) => line.startsWith(INTEGRITY_PREFIX))
    ?.slice(INTEGRITY_PREFIX.length)
    .trim();

  if (integrity === undefined || integrity === "")
    throw new Error(`the bundle of ${contractDirectory} printed no integrity:\n${output}`);

  const git = (...args: string[]) =>
    runChecked("git", ["-C", repository, ...args], { env: { ...process.env, ...GIT_IDENTITY } });

  git("init", "-q");
  git("add", BUNDLE_DIRECTORY);
  git("commit", "-q", "-m", "Bundle the contract.");
  git("tag", BUNDLE_TAG);

  return {
    sourceLines: [
      `  ${CONTRACT_DIRECTORY}:`,
      `    git: { url: "${repository}", tag: ${BUNDLE_TAG}, directory: ${BUNDLE_DIRECTORY} }`,
      `    integrity: "${integrity}"`,
    ],
  };
}
