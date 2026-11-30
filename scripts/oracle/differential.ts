import { spawnSync } from "node:child_process";
import {
  cpSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parse } from "yaml";
import { type FileState, snapshotTree, writtenBetween } from "./call-recording.ts";
import { comparableTokens, isTokenCompared } from "./generated-tokens.ts";
import { loadOracleTools } from "./tool-modules.ts";

// The differential check of a generator family (design note `docs/maintainers/rust-design/families.md`, section 6).
// It runs the TypeScript `runCli` (through `tool-modules.ts`) and the Rust binary with the same argv, each on its own
// clean copy of one project, and compares the exit code, the two streams and every written file; a generated file
// compares as the oracle compares it (a token stream, the header and the manifest normalised), and a YAML document
// by its values. A family's correctness lens runs it on `examples/*` and on its option matrix.
//
//   node --experimental-transform-types --no-warnings --import ./scripts/ir-models/register.ts \
//     scripts/oracle/differential.ts <project directory> <argv...>
//
// The Rust binary is `SEAMPACT_BIN`, `target/debug/seampact` of the repository by default (`cargo build -p
// seampact-cli`). The project's config names the 1.x package of each first-party target, which the TypeScript CLI
// reads from the project's `node_modules`; the Rust copy has each exact 1.x string written as its short id first, as
// the oracle harness does. A target the Rust build has not built answers `config.target.not-built`: reported as such,
// never as a difference.

const REPOSITORY_ROOT = fileURLToPath(new URL("../..", import.meta.url));
const DEFAULT_RUST_BINARY = join(REPOSITORY_ROOT, "target/debug/seampact");
const CONFIG_FILE = "seampact.config.yaml";
const MANIFEST_FILE = ".seampact-manifest.json";
const INSTALLED_PACKAGES = "node_modules";
const CACHE_DIRECTORY = ".cache";
const FIXED_TODAY = "2026-01-01";
const YAML_EXTENSIONS = [".yaml", ".yml"];
const NOT_BUILT_CODE = "config.target.not-built";
const ROOT_TOKEN = "<root>";
const FIRST_PARTY_STRING = /(^|[\s"'[{,])@seampact\/codegen-([a-z-]+)(?=$|[\s"'\]},])/gm;
const PACKAGE_NAME = /@seampact\/codegen-([a-z-]+)(?![A-Za-z0-9_/-])/g;
const EXIT_OK = 0;
const EXIT_DIFFERENT = 1;
const EXIT_USAGE = 2;
const EXIT_NOT_BUILT = 3;

/** What one side of the run gave. */
interface SideRun {
  exit: number;
  stdout: string;
  stderr: string;
  written: Record<string, FileState>;
}

export type DifferentialOutcome =
  | { status: "match" }
  | { status: "not-built" }
  | { status: "differ"; differences: string[] };

export interface DifferentialInput {
  /** The project directory, copied for each side. */
  project: string;
  argv: readonly string[];
  /** The Rust binary; `SEAMPACT_BIN`, else the repository's debug build. */
  rustBinary?: string;
}

function projectCopy(project: string, side: string): string {
  const root = mkdtempSync(join(realpathSync(tmpdir()), `seampact-differential-${side}-`));

  cpSync(project, root, { recursive: true });

  return root;
}

const withoutRoot = (text: string, root: string): string => text.replaceAll(root, ROOT_TOKEN);

const shortIdsOf = (text: string): string => text.replace(PACKAGE_NAME, "$1");

/** The text of a config with each exact 1.x first-party string written as its short id, as the oracle harness does. */
export const withShortIds = (text: string): string => text.replace(FIRST_PARTY_STRING, "$1$2");

function configFilesBelow(root: string): string[] {
  return readdirSync(root, { recursive: true, encoding: "utf8" }).filter(
    (path) =>
      (path === CONFIG_FILE || path.endsWith(`/${CONFIG_FILE}`)) &&
      !path.split("/").includes(INSTALLED_PACKAGES),
  );
}

function rewriteConfigs(root: string): void {
  for (const path of configFilesBelow(root)) {
    const file = join(root, path);

    writeFileSync(file, withShortIds(readFileSync(file, "utf8")));
  }
}

async function typeScriptRun(root: string, argv: readonly string[]): Promise<SideRun> {
  const tools = await loadOracleTools();
  const stdout: string[] = [];
  const stderr: string[] = [];
  const before = snapshotTree(root, [INSTALLED_PACKAGES]);
  const savedCache = process.env.SEAMPACT_CACHE_DIR;

  process.env.SEAMPACT_CACHE_DIR = resolve(root, CACHE_DIRECTORY);

  try {
    const exit = await tools.runCli([...argv], {
      cwd: root,
      stdout: (text) => stdout.push(text),
      stderr: (text) => stderr.push(text),
      today: () => FIXED_TODAY,
    });

    return {
      exit,
      stdout: withoutRoot(stdout.join(""), root),
      stderr: withoutRoot(stderr.join(""), root),
      written: writtenBetween(before, snapshotTree(root, [INSTALLED_PACKAGES])),
    };
  } finally {
    if (savedCache === undefined) delete process.env.SEAMPACT_CACHE_DIR;
    else process.env.SEAMPACT_CACHE_DIR = savedCache;
  }
}

function rustRun(root: string, argv: readonly string[], binary: string): SideRun {
  const before = snapshotTree(root, [INSTALLED_PACKAGES]);
  const answer = spawnSync(binary, [...argv], {
    cwd: root,
    encoding: "utf8",
    env: { ...process.env, SEAMPACT_CACHE_DIR: resolve(root, CACHE_DIRECTORY) },
  });

  if (answer.error !== undefined)
    throw new Error(
      `cannot run ${binary}: ${answer.error.message}; build it with cargo build -p seampact-cli`,
    );

  return {
    exit: answer.status ?? -1,
    stdout: withoutRoot(answer.stdout, root),
    stderr: withoutRoot(answer.stderr, root),
    written: writtenBetween(before, snapshotTree(root, [INSTALLED_PACKAGES])),
  };
}

function manifestOf(text: string | undefined): { owner: unknown; paths: unknown[] } {
  const parsed: unknown = JSON.parse(text ?? "{}");
  const record = typeof parsed === "object" && parsed !== null ? parsed : {};
  const files: unknown = Reflect.get(record, "files");

  return {
    owner: Reflect.get(record, "owner"),
    paths: Array.isArray(files)
      ? files.map((file: unknown) =>
          typeof file === "object" && file !== null ? Reflect.get(file, "path") : file,
        )
      : [],
  };
}

// A file under a directory that holds a written manifest is generated output.
function generatedDirectories(written: Record<string, FileState>): string[] {
  return Object.keys(written)
    .filter((path) => path === MANIFEST_FILE || path.endsWith(`/${MANIFEST_FILE}`))
    .map((path) => path.slice(0, path.length - MANIFEST_FILE.length));
}

const isGenerated = (path: string, directories: readonly string[]): boolean =>
  directories.some((directory) => path.startsWith(directory));

function fileDifference(
  path: string,
  typeScript: FileState,
  rust: FileState,
  directories: readonly string[],
): string | undefined {
  const typeScriptText = typeScript.text;
  const rustText = rust.text;

  if (typeScriptText === undefined || rustText === undefined)
    return typeScript.sha256 === rust.sha256 ? undefined : `${path}: the bytes differ`;

  if (path.endsWith(MANIFEST_FILE)) {
    const expected = JSON.stringify(manifestOf(typeScriptText));
    const actual = JSON.stringify(manifestOf(rustText));

    return expected === actual ? undefined : `${path}: the manifest owner or file list differs`;
  }

  if (isGenerated(path, directories) && isTokenCompared(path)) {
    const expected = comparableTokens(path, typeScriptText).join(" ");
    const actual = comparableTokens(path, rustText).join(" ");

    return expected === actual ? undefined : `${path}: the token streams differ`;
  }

  if (YAML_EXTENSIONS.some((extension) => path.endsWith(extension))) {
    // The two writers quote scalars differently; the document is the same when its values are.
    const expected = JSON.stringify(parse(typeScriptText));
    const actual = JSON.stringify(parse(rustText));

    return expected === actual ? undefined : `${path}: the document differs`;
  }

  return typeScriptText === rustText ? undefined : `${path}: the text differs`;
}

function differences(typeScript: SideRun, rust: SideRun): string[] {
  const found: string[] = [];

  if (typeScript.exit !== rust.exit) found.push(`exit: ${typeScript.exit} against ${rust.exit}`);

  if (shortIdsOf(typeScript.stdout) !== shortIdsOf(rust.stdout)) found.push("stdout differs");

  if (shortIdsOf(typeScript.stderr) !== shortIdsOf(rust.stderr)) found.push("stderr differs");

  const directories = generatedDirectories(typeScript.written);
  const paths = new Set([...Object.keys(typeScript.written), ...Object.keys(rust.written)]);

  for (const path of [...paths].sort()) {
    const typeScriptFile = typeScript.written[path];
    const rustFile = rust.written[path];

    if (typeScriptFile === undefined) found.push(`${path}: written by Rust only`);
    else if (rustFile === undefined) found.push(`${path}: written by TypeScript only`);
    else {
      const difference = fileDifference(path, typeScriptFile, rustFile, directories);

      if (difference !== undefined) found.push(difference);
    }
  }

  return found;
}

const answersNotBuilt = (run: SideRun): boolean =>
  run.stdout.includes(NOT_BUILT_CODE) || run.stderr.includes(NOT_BUILT_CODE);

/** Runs `argv` on a clean copy of the project with each CLI and compares what they gave. */
export async function differential(input: DifferentialInput): Promise<DifferentialOutcome> {
  const binary = input.rustBinary ?? process.env.SEAMPACT_BIN ?? DEFAULT_RUST_BINARY;
  const typeScriptRoot = projectCopy(input.project, "ts");
  const rustRoot = projectCopy(input.project, "rust");

  try {
    rewriteConfigs(rustRoot);

    const typeScript = await typeScriptRun(typeScriptRoot, input.argv);
    const rust = rustRun(rustRoot, input.argv, binary);

    if (answersNotBuilt(rust)) return { status: "not-built" };

    const found = differences(typeScript, rust);

    return found.length === 0 ? { status: "match" } : { status: "differ", differences: found };
  } finally {
    rmSync(typeScriptRoot, { recursive: true, force: true });
    rmSync(rustRoot, { recursive: true, force: true });
  }
}

async function main(): Promise<number> {
  const [project, ...argv] = process.argv.slice(2);

  if (project === undefined || argv.length === 0) {
    console.error("usage: differential.ts <project directory> <argv...>");

    return EXIT_USAGE;
  }

  const outcome = await differential({ project: resolve(project), argv });

  if (outcome.status === "match") {
    console.log(`differential: ${argv.join(" ")} on ${project}: match`);

    return EXIT_OK;
  }

  if (outcome.status === "not-built") {
    console.log(
      `differential: ${argv.join(" ")} on ${project}: not built (a target of the project has no Rust family yet)`,
    );

    return EXIT_NOT_BUILT;
  }

  console.log(
    `differential: ${argv.join(" ")} on ${project}: ${outcome.differences.length} differences`,
  );

  for (const difference of outcome.differences) console.log(`  ${difference}`);

  return EXIT_DIFFERENT;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) process.exitCode = await main();
