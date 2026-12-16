import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parse } from "yaml";
import { ALL_TARGETS, SERVER_TARGETS } from "../../packages/core/spec/src/compatibility/index.ts";
import { FAMILY_CASE_PREFIX } from "./first-party-targets.ts";
import { EXPECTED_ROOT, FIXTURES_ROOT } from "./fixtures.ts";

// Writes the family cases, `fixtures/cli/family-<id>-<variant>/`, from the one table below (design note
// `docs/maintainers/rust-design/families.md`, section 6; README, "Family cases"). Each case is a `generate` then a
// `check` of a project whose config names the 1.x package of a first-party target, its providers linked as a real app
// links them. Run from the repository root with the compiler's flags, then record the cases:
//   node --experimental-transform-types --no-warnings --import ./scripts/ir-models/register.ts \
//     scripts/oracle/family-cases.ts
//   node scripts/oracle/cli.ts write 'cli/family-*'
// The script is rerunnable: it replaces every `family-*` case and removes the recorded outputs of a case it no longer
// writes.

export const CASES_ROOT = join(FIXTURES_ROOT, "cli");
export const EXPECTED_CASES_ROOT = join(EXPECTED_ROOT, "cli");
const REFERENCE_ROOT = join(FIXTURES_ROOT, "reference");
const TARGETS_ROOT = join(FIXTURES_ROOT, "../packages/targets");
const REFERENCE_WORKSPACE_FILE = "workspace.yaml";
const SHARED_DIRECTORY = "shared";

export const CONTRACT_DIRECTORY = "contract";
export const CONFIG_FILE = "seampact.config.yaml";
const OUTPUT_DIRECTORY = "src/__generated__";
const STUB_VERSION_SUFFIX = ".0.0";
const DEFAULT_REFERENCE_API = "tasks";
const SERVER_RUNTIME_PACKAGE = "@seampact/server-runtime";

export const OPTION_CASE_API = DEFAULT_REFERENCE_API;
export const JSON_INDENT = 2;

export const GENERATE_AND_CHECK = '{ "steps": [{ "argv": ["generate"] }, { "argv": ["check"] }] }';

export type Options = Record<string, unknown>;

/** What a target provides to the targets that read it, which is also the id of its entry. */
type ProviderKind = "types" | "validators" | "client";

interface EntrySpec {
  id: string;
  use: string;
  options?: Options;
  needs: readonly ProviderKind[];
}

const packageOf = (shortId: string): string => `@seampact/codegen-${shortId}`;

// The providers a case links, as a real app does: the TypeScript types, the zod validators, the fetch client.
const LINKED_PROVIDERS: Readonly<Record<ProviderKind, EntrySpec>> = {
  types: { id: "types", use: packageOf("ts"), needs: [] },
  validators: { id: "validators", use: packageOf("zod"), needs: [] },
  client: { id: "client", use: packageOf("fetch"), needs: ["types"] },
};

const PROVIDER_ORDER: readonly ProviderKind[] = ["types", "validators", "client"];

/** One value of an enumerated option, as the family cases run it. */
export interface OptionCase {
  variant: string;
  options: Options;
  /** The entry's `artefacts` member, for the native cases that switch an artefact on. */
  artefacts?: Options;
}

interface FamilyTarget {
  /** The short id, which names the cases. */
  id: string;
  /** The id of the target's own entry. */
  entryId: string;
  /** The kinds of provider the target reads. */
  needs: readonly ProviderKind[];
  /** The options of the base cases; each option case adds its own to them. */
  baseOptions?: Options;
  optionCases: readonly OptionCase[];
}

const kebabCase = (name: string): string =>
  name.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`);

export const optionCase = (name: string, value: unknown, base: Options = {}): OptionCase => ({
  variant: `${kebabCase(name)}-${String(value)}`,
  options: { ...base, [name]: value },
});

const RULES_CASES = [optionCase("rules", "seampact-consistent")];

const NODE_SERVER_CASES = [
  optionCase("responses", "warn"),
  optionCase("bodyValidation", true),
  optionCase("frameworkEtag", "keep"),
  optionCase("catchAll", false),
];

const FRONT_SWITCH_CASES = (base: Options): OptionCase[] => [
  optionCase("errors", "data", base),
  optionCase("invalidate", "off", base),
  optionCase("staleTime", "contract", base),
  optionCase("infinite", "off", base),
];

const TANSTACK: Options = { query: "tanstack" };
const FETCH_QUERY: Options = { query: "fetch" };

// The 16 TypeScript targets of ADR 0031 "Target ids"; the native generators have their own cases.
const FAMILY_TARGETS: readonly FamilyTarget[] = [
  { id: "ts", entryId: "types", needs: [], optionCases: [] },
  { id: "zod", entryId: "validators", needs: [], optionCases: RULES_CASES },
  { id: "yup", entryId: "validators", needs: [], optionCases: RULES_CASES },
  { id: "class-validator", entryId: "validators", needs: [], optionCases: RULES_CASES },
  {
    id: "fetch",
    entryId: "client",
    needs: ["types"],
    optionCases: [optionCase("errorStyle", "throw")],
  },
  {
    id: "axios",
    entryId: "client",
    needs: ["types"],
    optionCases: [optionCase("errorStyle", "throw")],
  },
  { id: "hono", entryId: "server", needs: ["types", "validators"], optionCases: NODE_SERVER_CASES },
  {
    id: "express",
    entryId: "server",
    needs: ["types", "validators"],
    optionCases: NODE_SERVER_CASES,
  },
  {
    id: "fastify",
    entryId: "server",
    needs: ["types", "validators"],
    optionCases: [...NODE_SERVER_CASES, optionCase("compression", "off")],
  },
  {
    id: "nestjs",
    entryId: "server",
    needs: ["types", "validators"],
    optionCases: [...NODE_SERVER_CASES, optionCase("reply", "interceptor")],
  },
  {
    id: "nextjs",
    entryId: "server",
    needs: ["types", "validators"],
    optionCases: NODE_SERVER_CASES,
  },
  {
    id: "adonis",
    entryId: "server",
    needs: ["types", "validators"],
    optionCases: [...NODE_SERVER_CASES, optionCase("rules", "seampact-consistent")],
  },
  { id: "msw", entryId: "mocks", needs: ["types"], optionCases: [] },
  {
    id: "react",
    entryId: "queries",
    needs: ["client"],
    baseOptions: TANSTACK,
    optionCases: [
      ...["swr", "rtk", "fetch"].map((query) => optionCase("query", query)),
      ...FRONT_SWITCH_CASES(TANSTACK),
      optionCase("useClientDirective", "off", TANSTACK),
    ],
  },
  {
    id: "vue",
    entryId: "queries",
    needs: ["client"],
    baseOptions: TANSTACK,
    optionCases: [
      ...["pinia-colada", "fetch"].map((query) => optionCase("query", query)),
      ...FRONT_SWITCH_CASES(TANSTACK),
    ],
  },
  {
    id: "angular",
    entryId: "queries",
    needs: ["client"],
    baseOptions: FETCH_QUERY,
    optionCases: [
      optionCase("errors", "data", FETCH_QUERY),
      optionCase("state", "ngrx", FETCH_QUERY),
      optionCase("state", "ngrx-signals", FETCH_QUERY),
    ],
  },
];

/** A contract the refusal cases run every target on: it compiles, and a target refuses forms of it. */
interface RefusalContract {
  variant: string;
  /** The directory under `fixtures/`. */
  directory: string;
  api: string;
}

const REFUSAL_CONTRACTS: readonly RefusalContract[] = [
  { variant: "golden-extensions", directory: "golden/extensions/contract", api: "studio" },
  { variant: "golden-bodies", directory: "golden/bodies/contract", api: "notes" },
];

interface FamilyCase {
  name: string;
  /** Copies the case's contract into `tree/contract/`. */
  contract: (destination: string) => void;
  api: string;
  target: FamilyTarget;
  options: Options;
}

export interface ReferenceApi {
  /** The api's name in `workspace.yaml`. */
  name: string;
  /** Its directory under `fixtures/reference/`, which names the case. */
  directory: string;
}

export function referenceApis(): ReferenceApi[] {
  const workspace: unknown = parse(
    readFileSync(join(REFERENCE_ROOT, REFERENCE_WORKSPACE_FILE), "utf8"),
  );
  const apis: unknown = (workspace as { workspace: { apis: unknown } }).workspace.apis;

  return Object.entries(apis as Record<string, string>).map(([name, path]) => ({
    name,
    directory: path.replace(/^\.\//, "").split("/")[0] ?? "",
  }));
}

// The apis a reference api relays, which its workspace holds too (`relays: tasks.getTask`).
const RELAYED_APIS: Readonly<Record<string, readonly string[]>> = {
  tasksService: ["tasks"],
  tasksServiceWrites: ["tasks"],
};

export function referenceContract(api: ReferenceApi): (destination: string) => void {
  return (destination) => {
    const held = [
      api,
      ...(RELAYED_APIS[api.name] ?? []).map((name) => {
        const relayed = referenceApis().find((candidate) => candidate.name === name);

        if (relayed === undefined) throw new Error(`the reference has no api '${name}'`);

        return relayed;
      }),
    ];

    for (const each of [...held.map((held) => held.directory), SHARED_DIRECTORY])
      cpSync(join(REFERENCE_ROOT, each), join(destination, each), { recursive: true });

    writeFileSync(
      join(destination, REFERENCE_WORKSPACE_FILE),
      [
        "workspace:",
        "  apis:",
        ...held.map((each) => `    ${each.name}: ./${each.directory}/api.yaml`),
        "  shared: ./shared/base.yaml",
        "",
      ].join("\n"),
    );
  };
}

function allCases(): FamilyCase[] {
  const cases: FamilyCase[] = [];

  for (const target of FAMILY_TARGETS) {
    const baseOptions = target.baseOptions ?? {};

    for (const api of referenceApis()) {
      cases.push({
        name: `${FAMILY_CASE_PREFIX}${target.id}-${api.directory}`,
        contract: referenceContract(api),
        api: api.name,
        target,
        options: baseOptions,
      });
    }

    const reference = referenceApis().find((api) => api.name === OPTION_CASE_API);

    if (reference === undefined) throw new Error(`the reference has no api '${OPTION_CASE_API}'`);

    for (const { variant, options } of target.optionCases) {
      cases.push({
        name: `${FAMILY_CASE_PREFIX}${target.id}-${variant}`,
        contract: referenceContract(reference),
        api: reference.name,
        target,
        options: { ...baseOptions, ...options },
      });
    }

    for (const refusal of REFUSAL_CONTRACTS) {
      cases.push({
        name: `${FAMILY_CASE_PREFIX}${target.id}-${refusal.variant}`,
        contract: (destination) =>
          cpSync(join(FIXTURES_ROOT, refusal.directory), destination, { recursive: true }),
        api: refusal.api,
        target,
        options: baseOptions,
      });
    }
  }

  return cases;
}

function entriesOf(familyCase: FamilyCase): unknown[] {
  const { target, api, options } = familyCase;
  const wanted = new Set<ProviderKind>(target.needs);

  // A provider's own links come with it (the client reads the types).
  for (const kind of [...wanted]) for (const need of LINKED_PROVIDERS[kind].needs) wanted.add(need);

  const entry = (
    id: string,
    use: string,
    entryOptions: Options,
    needs: readonly ProviderKind[],
  ) => ({
    id,
    use,
    apis: [api],
    ...(Object.keys(entryOptions).length === 0 ? {} : { options: entryOptions }),
    ...(needs.length === 0 ? {} : { link: Object.fromEntries(needs.map((need) => [need, need])) }),
  });
  const providers = PROVIDER_ORDER.filter((kind) => wanted.has(kind)).map((kind) => {
    const provider = LINKED_PROVIDERS[kind];

    return entry(provider.id, provider.use, {}, provider.needs);
  });
  const own = entry(target.entryId, packageOf(target.id), options, target.needs);

  return [...providers, own];
}

function configText(familyCase: FamilyCase): string {
  const lines = [
    `outDir: ${OUTPUT_DIRECTORY}`,
    "sources:",
    `  ${CONTRACT_DIRECTORY}: { path: ./${CONTRACT_DIRECTORY} }`,
    "targets:",
    ...entriesOf(familyCase).map((entry) => `  - ${JSON.stringify(entry)}`),
  ];

  return `${lines.join("\n")}\n`;
}

function generatorVersionOf(target: FamilyTarget): string {
  const manifest: unknown = JSON.parse(
    readFileSync(join(TARGETS_ROOT, `codegen-${target.id}`, "package.json"), "utf8"),
  );

  return String(Reflect.get(manifest as object, "version"));
}

// The framework and library packages the compatibility check reads from `node_modules`, at the first tested major.
function installedPackagesOf(target: FamilyTarget): Map<string, string> {
  const record = ALL_TARGETS.find((each) => each.package === packageOf(target.id));
  const packages = new Map<string, string>();

  if (record === undefined) return packages;

  const major = (majors: readonly number[]): number => majors[0] ?? 0;

  packages.set(
    record.framework.package,
    `${record.framework.tested[0]?.major ?? 0}${STUB_VERSION_SUFFIX}`,
  );

  for (const library of record.libraries ?? [])
    packages.set(library.package, `${major(library.testedMajors)}${STUB_VERSION_SUFFIX}`);

  for (const own of record.ownValidators) packages.set(own.library, `1${STUB_VERSION_SUFFIX}`);

  return packages;
}

// What the generate-time check reads of the installed runtime: its version module, at the generator's version.
function writeServerRuntimeStub(tree: string, version: string): void {
  const directory = join(tree, "node_modules", SERVER_RUNTIME_PACKAGE);

  mkdirSync(directory, { recursive: true });
  writeFileSync(
    join(directory, "package.json"),
    `${JSON.stringify({ name: SERVER_RUNTIME_PACKAGE, version, exports: { "./version": "./version.cjs" } }, null, JSON_INDENT)}\n`,
  );
  writeFileSync(
    join(directory, "version.cjs"),
    `exports.SERVER_RUNTIME_VERSION = ${JSON.stringify(version)};\n`,
  );
}

function writeCase(familyCase: FamilyCase): void {
  const directory = join(CASES_ROOT, familyCase.name);
  const tree = join(directory, "tree");

  mkdirSync(tree, { recursive: true });
  familyCase.contract(join(tree, CONTRACT_DIRECTORY));
  writeFileSync(join(tree, CONFIG_FILE), configText(familyCase));
  writeFileSync(join(directory, "cli.json"), `${GENERATE_AND_CHECK}\n`);

  if (SERVER_TARGETS.some((record) => record.package === packageOf(familyCase.target.id)))
    writeServerRuntimeStub(tree, generatorVersionOf(familyCase.target));

  for (const [name, version] of installedPackagesOf(familyCase.target)) {
    const packageDirectory = join(tree, "node_modules", name);

    mkdirSync(packageDirectory, { recursive: true });
    writeFileSync(
      join(packageDirectory, "package.json"),
      `${JSON.stringify({ name, version }, null, JSON_INDENT)}\n`,
    );
  }
}

const familyDirectories = (root: string): string[] =>
  existsSync(root)
    ? readdirSync(root)
        .filter((name) => name.startsWith(FAMILY_CASE_PREFIX))
        .sort()
    : [];

/** Replaces every family case with the table's, and drops the recorded outputs of a case no longer written. */
export function writeFamilyCases(): string[] {
  const cases = allCases();
  const names = new Set(cases.map((familyCase) => familyCase.name));

  for (const name of familyDirectories(CASES_ROOT))
    rmSync(join(CASES_ROOT, name), { recursive: true });

  for (const name of familyDirectories(EXPECTED_CASES_ROOT))
    if (!names.has(name)) rmSync(join(EXPECTED_CASES_ROOT, name), { recursive: true });

  for (const familyCase of cases) writeCase(familyCase);

  return [...names];
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const written = writeFamilyCases();

  console.log(`family-cases: wrote ${written.length} cases below ${CASES_ROOT}`);
}
