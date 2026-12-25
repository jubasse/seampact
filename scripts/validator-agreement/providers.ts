import { join } from "node:path";
import { pathToFileURL } from "node:url";
import matrix from "../../packages/core/spec/compatibility/matrix.json" with { type: "json" };
import type { AgreementRow } from "../golden/agreement.ts";
import { REPO_ROOT } from "../golden/repo-root.ts";
import {
  type AgreementProject,
  API_NAME,
  type ProviderEntry,
  TYPES_ENTRY_ID,
} from "./agreement-project.ts";

const INPUT_ISSUES_ENTRY = join(REPO_ROOT, "packages/runtime/server-runtime/src/input-issues.ts");
const BODY_PART = "body";

// Ajv validates the JSON Schema itself and has no native mode, so its target takes no `rules` option.
const PROVIDERS_WITHOUT_RULES: ReadonlySet<string> = new Set(["ajv"]);

const OWN_VALIDATORS_DIRECTORY = "validators";

// The providers whose schema modules export plain library schemas that a support module wraps into a Standard Schema.
const WRAPS_STANDARD_SCHEMA: ReadonlySet<string> = new Set(["yup"]);

// class-validator's DTOs read decorator metadata, so the polyfill loads before any generated module.
const NEEDS_DECORATOR_METADATA: ReadonlySet<string> = new Set(["class-validator"]);

export interface StandardResult {
  value?: unknown;
  issues?: readonly { path?: readonly PropertyKey[] }[];
}

interface StandardSchema {
  "~standard": { validate(value: unknown): Promise<StandardResult> | StandardResult };
}

export interface Verdict {
  verdict: "accept" | "reject";
  rules: string[];
  value?: unknown;
}

export interface ProviderValidators {
  id: string;
  verdictOf(row: AgreementRow, payload: unknown): Promise<Verdict>;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

async function importModule(path: string): Promise<Record<string, unknown>> {
  const loaded: unknown = await import(pathToFileURL(path).href);

  if (!isRecord(loaded)) throw new Error(`${path} is not a module`);

  return loaded;
}

const FIRST_PARTY_VALIDATORS = matrix.firstPartyProviders.filter(
  (provider) => provider.kind === "validators",
);

// The validators a server target generates itself, each with the target's `use` name.
const OWN_VALIDATORS = matrix.serverTargets.flatMap((target) =>
  target.ownValidators.map((validator) => ({ id: validator.id, use: target.framework.id })),
);

/**
 * The ids of the validators of the compatibility matrix, the first-party providers then the validators a target
 * generates itself; the runner covers each or fails by name.
 */
export function validatorProviderIds(): string[] {
  return [...FIRST_PARTY_VALIDATORS, ...OWN_VALIDATORS].map((provider) => provider.id);
}

// A provider renders the contract's own checks under `rules: seampact-consistent`, which every provider agrees on;
// its default renders the library's native rules.
function rulesOption(providerId: string): Record<string, string> {
  return PROVIDERS_WITHOUT_RULES.has(providerId) ? {} : { rules: "seampact-consistent" };
}

/** The config entries that generate each provider's validators. */
export function providerEntries(): ProviderEntry[] {
  const firstParty = FIRST_PARTY_VALIDATORS.map(({ id }) => ({
    id,
    use: id,
    options: rulesOption(id),
  }));
  // A server target writes only its validators: its boundary would need a server runtime and framework routes.
  const own = OWN_VALIDATORS.map(({ id, use }) => ({
    id,
    use,
    options: rulesOption(id),
    link: { types: TYPES_ENTRY_ID },
    artefacts: { boundary: false },
  }));

  return [...firstParty, ...own];
}

async function yupStandardSchemaOf(
  outputDirectory: string,
): Promise<(schema: unknown) => StandardSchema> {
  const wrap = (await importModule(join(outputDirectory, "yup-support.ts"))).standardSchemaOf;

  if (typeof wrap !== "function")
    throw new Error("yup-support.ts does not export standardSchemaOf");

  return (schema) => wrap(schema);
}

function schemaOf(schemas: Record<string, unknown>, row: AgreementRow): StandardSchema {
  const schema = schemas[`${row.schema}Schema`];

  if (!isStandardSchema(schema)) {
    throw new Error(`${row.id}: no generated ${row.direction} validator for ${row.schema}`);
  }

  return schema;
}

function isStandardSchema(value: unknown): value is StandardSchema {
  return (
    isRecord(value) &&
    isRecord(value["~standard"]) &&
    typeof value["~standard"].validate === "function"
  );
}

interface InputIssue {
  pointer: string;
  rule: string;
}

// The server boundary's own naming of the issues, so the runner compares the rules a boundary would render.
type IssueNamer = (candidate: unknown, issues: readonly object[]) => InputIssue[];

async function boundaryIssueNamer(): Promise<IssueNamer> {
  const named = (await importModule(INPUT_ISSUES_ENTRY)).inputIssues;

  if (typeof named !== "function")
    throw new Error("the server runtime does not export inputIssues");

  return (candidate, issues) => named(candidate, issues);
}

function verdictFrom(result: StandardResult, payload: unknown, nameIssues: IssueNamer): Verdict {
  if (result.issues === undefined) return { verdict: "accept", rules: [], value: result.value };

  const candidate = { [BODY_PART]: payload };
  // A prototype link keeps a library's own issue members (`code`, `origin`) that a spread would drop.
  const underBody = result.issues.map((issue) =>
    Object.create(issue, { path: { value: [BODY_PART, ...(issue.path ?? [])] } }),
  );
  const rules = nameIssues(candidate, underBody).map((issue) => `${issue.pointer} ${issue.rule}`);

  return { verdict: "reject", rules: [...new Set(rules)].sort() };
}

/** Imports one provider's schema modules from the project the binary generated them into. */
export async function loadProviderValidators(
  providerId: string,
  project: AgreementProject,
): Promise<ProviderValidators> {
  const own = OWN_VALIDATORS.some((provider) => provider.id === providerId);
  const validatorsRoot = join(
    project.outputDirectory,
    providerId,
    API_NAME,
    own ? OWN_VALIDATORS_DIRECTORY : "",
  );

  if (NEEDS_DECORATOR_METADATA.has(providerId)) {
    await importModule(join(project.root, "node_modules", "reflect-metadata", "Reflect.js"));
  }

  // yup's schema modules export plain yup schemas; its support module wraps them into the contract's Standard Schema.
  const standardSchemaOf = WRAPS_STANDARD_SCHEMA.has(providerId)
    ? await yupStandardSchemaOf(validatorsRoot)
    : undefined;
  const modules = {
    input: await importModule(join(validatorsRoot, "schemas/input.ts")),
    output: await importModule(join(validatorsRoot, "schemas/output.ts")),
  };

  const nameIssues = await boundaryIssueNamer();

  return {
    id: providerId,
    async verdictOf(row, payload) {
      const generated = schemaOf(modules[row.direction], row);
      const schema = standardSchemaOf === undefined ? generated : standardSchemaOf(generated);

      return verdictFrom(await schema["~standard"].validate(payload), payload, nameIssues);
    },
  };
}
