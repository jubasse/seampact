import { existsSync, mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { EXPECTED_ROOT } from "./fixtures.ts";
import {
  CASES_ROOT,
  CONFIG_FILE,
  CONTRACT_DIRECTORY,
  EXPECTED_CASES_ROOT,
  GENERATE_AND_CHECK,
  type Options,
  OPTION_CASE_API,
  referenceApis,
  referenceContract,
} from "./family-cases.ts";
import {
  NATIVE_CASE_PREFIX,
  NATIVE_ENTRY_ID,
  NATIVE_TARGETS,
  type NativeTarget,
} from "./native-targets.ts";

// Writes the native cases, `fixtures/cli/native-<id>-<variant>/`, from the table of `native-targets.ts` (design note
// `docs/maintainers/rust-design/families.md`, section 6; README, "Native cases"). Each case is a `generate` then a
// `check` of a project whose config names the 1.x package of a native target. Run from the repository root with the
// compiler's flags, then record the TypeScript side of the cases and the native trees:
//   node --experimental-transform-types --no-warnings --import ./scripts/ir-models/register.ts \
//     scripts/oracle/native-cases.ts
//   node scripts/oracle/cli.ts write 'cli/native-*'
//   node --experimental-transform-types --no-warnings --import ./scripts/ir-models/register.ts \
//     scripts/oracle/native-record.ts --work <scratch directory>
// The script is rerunnable: it replaces every `native-*` case and removes the recorded outputs of a case it no longer
// writes.

/** The recorded native trees, one directory per target and variant. */
export const NATIVE_EXPECTED_ROOT = join(EXPECTED_ROOT, "native");

/** One native case: a target on one contract, with its options. */
export interface NativeCase {
  /** The case directory name, `native-<id>-<variant>`. */
  name: string;
  /** The part of the name after the target id, which names the recorded tree. */
  variant: string;
  target: NativeTarget;
  /** The api's name in `workspace.yaml`. */
  api: string;
  /** Copies the case's contract into `tree/contract/`. */
  contract: (destination: string) => void;
  options: Options;
  /** The entry's `artefacts` member; absent when the case switches none. */
  artefacts?: Options;
}

export function allNativeCases(): NativeCase[] {
  const cases: NativeCase[] = [];
  const apis = referenceApis();
  const optionApi = apis.find((api) => api.name === OPTION_CASE_API);

  if (optionApi === undefined) throw new Error(`the reference has no api '${OPTION_CASE_API}'`);

  for (const target of NATIVE_TARGETS) {
    for (const api of apis.filter((each) => !(each.directory in target.refusedApis)))
      cases.push({
        name: `${NATIVE_CASE_PREFIX}${target.id}-${api.directory}`,
        variant: api.directory,
        target,
        api: api.name,
        contract: referenceContract(api),
        options: target.baseOptions,
      });

    for (const { variant, options, artefacts } of target.optionCases)
      cases.push({
        name: `${NATIVE_CASE_PREFIX}${target.id}-${variant}`,
        variant,
        target,
        api: optionApi.name,
        contract: referenceContract(optionApi),
        options: { ...target.baseOptions, ...options },
        ...(artefacts === undefined ? {} : { artefacts }),
      });
  }

  return cases;
}

/** The entry of a native case's config, in the 1.x shape of a native entry. */
export function entryOf(nativeCase: NativeCase): Record<string, unknown> {
  const { target, api, options, artefacts } = nativeCase;

  return {
    id: NATIVE_ENTRY_ID,
    ...(target.entryOut === undefined ? {} : { out: target.entryOut }),
    use: target.use,
    api,
    ...(Object.keys(options).length === 0 ? {} : { options }),
    ...(artefacts === undefined ? {} : { artefacts }),
  };
}

export function configText(nativeCase: NativeCase): string {
  const lines = [
    `outDir: ${nativeCase.target.outDir}`,
    "openapi: none",
    "sources:",
    `  ${CONTRACT_DIRECTORY}: { path: ./${CONTRACT_DIRECTORY} }`,
    "targets:",
    `  - ${JSON.stringify(entryOf(nativeCase))}`,
  ];

  return `${lines.join("\n")}\n`;
}

function writeCase(nativeCase: NativeCase): void {
  const directory = join(CASES_ROOT, nativeCase.name);
  const tree = join(directory, "tree");

  mkdirSync(tree, { recursive: true });
  nativeCase.contract(join(tree, CONTRACT_DIRECTORY));
  writeFileSync(join(tree, CONFIG_FILE), configText(nativeCase));
  writeFileSync(join(directory, "cli.json"), `${GENERATE_AND_CHECK}\n`);

  for (const [path, text] of Object.entries(nativeCase.target.projectFiles)) {
    mkdirSync(dirname(join(tree, path)), { recursive: true });
    writeFileSync(join(tree, path), text);
  }
}

const nativeDirectories = (root: string): string[] =>
  existsSync(root)
    ? readdirSync(root)
        .filter((name) => name.startsWith(NATIVE_CASE_PREFIX))
        .sort()
    : [];

/** Replaces every native case with the table's, and drops the recorded outputs of a case no longer written. */
export function writeNativeCases(): string[] {
  const cases = allNativeCases();
  const names = new Set(cases.map((nativeCase) => nativeCase.name));

  for (const name of nativeDirectories(CASES_ROOT))
    rmSync(join(CASES_ROOT, name), { recursive: true });

  for (const name of nativeDirectories(EXPECTED_CASES_ROOT))
    if (!names.has(name)) rmSync(join(EXPECTED_CASES_ROOT, name), { recursive: true });

  for (const nativeCase of cases) writeCase(nativeCase);

  return [...names];
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const written = writeNativeCases();

  console.log(`native-cases: wrote ${written.length} cases below ${CASES_ROOT}`);
}
