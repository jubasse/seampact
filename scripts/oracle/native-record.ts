import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { CASES_ROOT, CONFIG_FILE, CONTRACT_DIRECTORY } from "./family-cases.ts";
import { type BundledContract, bundleContract } from "./native-bundle.ts";
import { allNativeCases, NATIVE_EXPECTED_ROOT, type NativeCase } from "./native-cases.ts";
import { type NativeProject, prepareProject, stopGradleDaemons } from "./native-runtimes.ts";
import { NATIVE_TARGETS, type NativeRuntime } from "./native-targets.ts";

// Records the 1.x native generators' output for every native case, by their runtimes, into
// `fixtures/expected/native/<id>/<variant>/` (README, "Native cases"). Run from the repository root with the
// compiler's flags; `--work` is a directory for the installs, bundles and builds (it can be deleted afterwards):
//   node --experimental-transform-types --no-warnings --import ./scripts/ir-models/register.ts \
//     scripts/oracle/native-record.ts --work <directory> [--runtime php|python|jvm] [--target <id>] [--verify]
// `--verify` records beside the committed trees and exits 1 on any difference, which the re-record check of CI runs.

const PATH_CONTRACT_SOURCE = `  ${CONTRACT_DIRECTORY}: { path: ./${CONTRACT_DIRECTORY} }`;
const RUNTIMES: readonly NativeRuntime[] = ["php", "python", "jvm"];
const VERIFY_DIRECTORY = "verify-expected";
const MAX_REPORTED_DIFFERENCES = 20;
const FAILURE_LINE_LIMIT = 900;

function filesBelow(directory: string): string[] {
  return readdirSync(directory, { withFileTypes: true })
    .sort((left, right) => (left.name < right.name ? -1 : left.name > right.name ? 1 : 0))
    .flatMap((entry) =>
      entry.isDirectory()
        ? filesBelow(join(directory, entry.name)).map((name) => join(entry.name, name))
        : [entry.name],
    );
}

/** The case's config with its path source replaced by the bundle's git source. */
function configOf(nativeCase: NativeCase, bundled: BundledContract): string {
  const config = readFileSync(join(CASES_ROOT, nativeCase.name, "tree", CONFIG_FILE), "utf8");

  if (!config.includes(`${PATH_CONTRACT_SOURCE}\n`))
    throw new Error(`${nativeCase.name}: the config has no line '${PATH_CONTRACT_SOURCE}'`);

  return config.replace(`${PATH_CONTRACT_SOURCE}\n`, `${bundled.sourceLines.join("\n")}\n`);
}

function recordCase(
  nativeCase: NativeCase,
  project: NativeProject,
  bundled: BundledContract,
  recordedRoot: string,
): number {
  const outDirectory = join(project.directory, nativeCase.target.outDir);

  rmSync(outDirectory, { recursive: true, force: true });
  writeFileSync(join(project.directory, CONFIG_FILE), configOf(nativeCase, bundled));
  project.generate();
  project.check();

  const names = filesBelow(outDirectory);

  if (names.length === 0)
    throw new Error(
      `${nativeCase.name}: the runtime wrote no file below ${nativeCase.target.outDir}`,
    );

  const destination = join(recordedRoot, nativeCase.target.id, nativeCase.variant);

  rmSync(destination, { recursive: true, force: true });

  for (const name of names) {
    const file = join(destination, nativeCase.target.outDir, name);

    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, readFileSync(join(outDirectory, name)));
  }

  return names.length;
}

/** Every difference between two recorded trees of one case, as lines. */
function treeDifferences(committed: string, recorded: string): string[] {
  const read = (root: string): Map<string, Buffer> => {
    try {
      return new Map(filesBelow(root).map((name) => [name, readFileSync(join(root, name))]));
    } catch (error) {
      if (error instanceof Error && Reflect.get(error, "code") === "ENOENT") return new Map();

      throw error;
    }
  };

  const before = read(committed);
  const after = read(recorded);
  const names = new Set([...before.keys(), ...after.keys()]);

  return [...names].sort().flatMap((name) => {
    const old = before.get(name);
    const now = after.get(name);

    if (old === undefined) return [`${name}: not recorded yet`];

    if (now === undefined) return [`${name}: no longer written`];

    return old.equals(now) ? [] : [`${name}: differs`];
  });
}

function main(): void {
  const { values } = parseArgs({
    options: {
      work: { type: "string" },
      runtime: { type: "string" },
      target: { type: "string", multiple: true },
      verify: { type: "boolean", default: false },
      "keep-going": { type: "boolean", default: false },
    },
  });

  if (values.work === undefined)
    throw new Error("pass --work <directory> for the installs and builds");

  const work = resolve(values.work);
  const runtime = values.runtime;

  if (runtime !== undefined && !RUNTIMES.some((known) => known === runtime))
    throw new Error(`--runtime is one of ${RUNTIMES.join(", ")}`);

  const targets = NATIVE_TARGETS.filter(
    (target) =>
      (runtime === undefined || target.runtime === runtime) &&
      (values.target === undefined || values.target.includes(target.id)),
  );

  if (targets.length === 0) throw new Error("no native target matches --runtime and --target");

  const recordedRoot = values.verify ? join(work, VERIFY_DIRECTORY) : NATIVE_EXPECTED_ROOT;
  const environment = { cacheDirectory: join(work, "cache") };
  const bundles = new Map<string, BundledContract>();
  const projects: NativeProject[] = [];
  const differences: string[] = [];
  const failures: string[] = [];

  try {
    for (const target of targets) {
      const started = Date.now();
      const project = prepareProject(target, work, environment);
      const cases = allNativeCases().filter((nativeCase) => nativeCase.target.id === target.id);
      let fileCount = 0;

      projects.push(project);

      for (const nativeCase of cases) {
        const bundled =
          bundles.get(nativeCase.api) ??
          bundleContract(
            join(CASES_ROOT, nativeCase.name, "tree", CONTRACT_DIRECTORY),
            join(work, "bundles", nativeCase.api),
          );

        bundles.set(nativeCase.api, bundled);

        try {
          fileCount += recordCase(nativeCase, project, bundled, recordedRoot);
        } catch (error) {
          if (!values["keep-going"]) throw error;

          failures.push(
            `${nativeCase.name}: ${error instanceof Error ? error.message : String(error)}`,
          );

          continue;
        }

        if (values.verify)
          differences.push(
            ...treeDifferences(
              join(NATIVE_EXPECTED_ROOT, target.id, nativeCase.variant),
              join(recordedRoot, target.id, nativeCase.variant),
            ).map((line) => `${target.id}/${nativeCase.variant}/${line}`),
          );
      }

      console.log(
        `native-record: ${target.id} (${target.runtime}): ${cases.length} cases, ${fileCount} files, ${Math.round((Date.now() - started) / 1000)} s`,
      );
    }
  } finally {
    stopGradleDaemons(projects);
  }

  for (const failure of failures)
    console.error(`native-record: refused: ${failure.slice(0, FAILURE_LINE_LIMIT)}`);

  if (failures.length > 0) process.exitCode = 1;

  if (differences.length > 0) {
    console.error(
      `native-record: the recorded trees differ from the 1.x generators' output (${differences.length}); re-record and commit:`,
    );

    for (const line of differences.slice(0, MAX_REPORTED_DIFFERENCES)) console.error(`  ${line}`);

    process.exitCode = 1;
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
