import { spawnSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { parseDocument } from "yaml";
import { requiredSeampactBinary } from "../consumers/seampact-binary.ts";
import { REPO_ROOT } from "../shared/repo-root.ts";
import { AGREEMENT_DIRECTORY } from "./agreement.ts";

// The temporary project the binary generates every provider's validators into, from a copy of the agreement contract.

export const API_NAME = "agreement";
const CONTRACT_DIRECTORY = "contract";
const API_FILE = "api.yaml";
const SCHEMAS_FILE = "schemas.yaml";
const OUTPUT_DIRECTORY = "generated";
const IR_DIRECTORY = "ir";

export const TYPES_ENTRY_ID = "types";

// The libraries the binary checks for and the generated validators import.
const LINKED_LIBRARIES = [
  "zod",
  "yup",
  "class-validator",
  "class-transformer",
  "reflect-metadata",
  "ajv",
  "@vinejs/vine",
  "fastify",
  "@adonisjs/core",
];
const LIBRARY_HOMES = ["packages/runtime/server-runtime/node_modules", "node_modules"];

/** One validators entry of the project's config; its generated tree lands under `generated/<id>`. */
export interface ProviderEntry {
  id: string;
  use: string;
  options: Readonly<Record<string, unknown>>;
  /** The artefacts of the target switched off or configured, as the config's `artefacts`. */
  artefacts?: Readonly<Record<string, boolean>>;
  link?: Readonly<Record<string, string>>;
}

export interface GenerateOutcome {
  succeeded: boolean;
  output: string;
}

export interface AgreementProject {
  root: string;
  outputDirectory: string;
  /** The IR of the contract as it stands, compiled by the binary. */
  compileIr(): Record<string, unknown>;
  generate(): GenerateOutcome;
  /** Removes these schemas, and the routes that use one, from the project's copy of the contract. */
  cutSchemas(removed: ReadonlySet<string>): void;
  remove(): void;
}

function linkLibrary(root: string, library: string): void {
  const source = LIBRARY_HOMES.map((home) => join(REPO_ROOT, home, library)).find(existsSync);

  if (source === undefined) {
    throw new Error(`${library} is not installed in the repository: run \`pnpm install\``);
  }

  const link = join(root, "node_modules", library);

  mkdirSync(dirname(link), { recursive: true });
  symlinkSync(source, link, "dir");
}

function configOf(providers: readonly ProviderEntry[]): object {
  const apis = [API_NAME];
  const entries = providers.map((provider) => ({ ...provider, apis }));

  return {
    outDir: OUTPUT_DIRECTORY,
    sources: { [API_NAME]: { path: `./${CONTRACT_DIRECTORY}` } },
    targets: [{ id: TYPES_ENTRY_ID, use: "ts", apis }, ...entries],
  };
}

function writeProject(root: string, providers: readonly ProviderEntry[]): void {
  mkdirSync(join(root, CONTRACT_DIRECTORY));

  for (const file of [API_FILE, SCHEMAS_FILE]) {
    copyFileSync(join(REPO_ROOT, AGREEMENT_DIRECTORY, file), join(root, CONTRACT_DIRECTORY, file));
  }

  // A JSON document is a YAML document.
  writeFileSync(join(root, "seampact.config.yaml"), JSON.stringify(configOf(providers)));
  writeFileSync(join(root, "package.json"), '{ "type": "module" }\n');
  writeFileSync(
    join(root, "tsconfig.json"),
    JSON.stringify({ compilerOptions: { target: "ES2024", experimentalDecorators: true } }),
  );

  for (const library of LINKED_LIBRARIES) linkLibrary(root, library);
}

function editYaml(path: string, edit: (document: ReturnType<typeof parseDocument>) => void): void {
  const document = parseDocument(readFileSync(path, "utf8"));

  edit(document);
  writeFileSync(path, document.toString());
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function cutRoutes(apiPath: string, removed: ReadonlySet<string>): void {
  editYaml(apiPath, (document) => {
    const contract: unknown = document.toJS();

    if (!isRecord(contract) || !isRecord(contract.surfaces)) {
      throw new Error(`${apiPath} declares no surfaces`);
    }

    for (const [surface, declared] of Object.entries(contract.surfaces)) {
      const routes = isRecord(declared) && isRecord(declared.routes) ? declared.routes : {};

      for (const [name, route] of Object.entries(routes)) {
        if (!isRecord(route)) continue;

        if ([route.input, route.output].some((used) => removed.has(String(used)))) {
          document.deleteIn(["surfaces", surface, "routes", name]);
        }
      }
    }
  });
}

/** A fresh project holding the whole agreement contract and one entry per provider. */
export function createAgreementProject(providers: readonly ProviderEntry[]): AgreementProject {
  const binary = requiredSeampactBinary();
  const root = mkdtempSync(join(tmpdir(), "seampact-agreement-"));
  const remove = () => rmSync(root, { recursive: true, force: true });

  try {
    writeProject(root, providers);
  } catch (error) {
    remove();

    throw error;
  }

  const run = (args: readonly string[]): GenerateOutcome => {
    const result = spawnSync(binary, args, { cwd: root, encoding: "utf8" });

    if (result.error !== undefined) throw result.error;

    return { succeeded: result.status === 0, output: `${result.stdout}${result.stderr}` };
  };

  return {
    root,
    outputDirectory: join(root, OUTPUT_DIRECTORY),
    compileIr() {
      const compiled = run(["compile", "--out", IR_DIRECTORY]);

      if (!compiled.succeeded) {
        throw new Error(`the agreement contract does not compile:\n${compiled.output}`);
      }

      const ir: unknown = JSON.parse(
        readFileSync(join(root, IR_DIRECTORY, `${API_NAME}.ir.json`), "utf8"),
      );

      if (!isRecord(ir)) throw new Error("the compiled agreement IR is not an object");

      return ir;
    },
    generate: () => run(["generate"]),
    cutSchemas(removed) {
      editYaml(join(root, CONTRACT_DIRECTORY, SCHEMAS_FILE), (document) => {
        for (const id of removed) document.delete(id);
      });
      cutRoutes(join(root, CONTRACT_DIRECTORY, API_FILE), removed);
    },
    remove,
  };
}
