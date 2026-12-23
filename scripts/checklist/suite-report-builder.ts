// Test support: reports in the format `seampact test server` writes, built from the shipped case files, so the release
// gate is tested over the ids and targets the cases really hold.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { type CaseOutcome, SUITE_REPORT_FORMAT } from "./suite-reports.ts";

const SHIPPED_CASES = new URL("../../crates/test-server/cases/", import.meta.url);

/** A checklist id a case proves, scoped to some targets when written as an object. */
type ShippedCheck = string | { id: string; targets?: readonly string[] };

/** The members of a case file a report is built from. */
export interface ShippedCase {
  id: string;
  title: string;
  checks: readonly ShippedCheck[];
  targets?: readonly string[];
}

export interface CaseResult {
  id: string;
  title: string;
  checks: readonly string[];
  outcome: CaseOutcome;
  failures: readonly string[];
  reason?: string;
}

interface CheckResult {
  outcome: CaseOutcome;
  cases: readonly string[];
}

export interface SuiteReport {
  format: typeof SUITE_REPORT_FORMAT;
  target: string;
  profile: string;
  cases: readonly CaseResult[];
  checks: Readonly<Record<string, CheckResult>>;
}

export function shippedCase(id: string): ShippedCase {
  return JSON.parse(readFileSync(fileURLToPath(new URL(`${id}.json`, SHIPPED_CASES)), "utf8"));
}

/** The case's id, title and the checklist ids it proves in a report of [target]. */
export function caseHeader(
  shipped: ShippedCase,
  target: string,
): Pick<CaseResult, "id" | "title" | "checks"> {
  const checks = shipped.checks.flatMap((check) => {
    if (typeof check === "string") return [check];

    return check.targets === undefined || check.targets.includes(target) ? [check.id] : [];
  });

  return { id: shipped.id, title: shipped.title, checks };
}

export function refusedResult(shipped: ShippedCase, reason: string, target: string): CaseResult {
  return { ...caseHeader(shipped, target), outcome: "refused", failures: [], reason };
}

/** A report of [cases], whose [wholeSuiteIds] are proved by all of them together. */
export function suiteReportOf(
  run: { target: string; profile: string },
  cases: readonly CaseResult[],
  wholeSuiteIds: readonly string[] = [],
): SuiteReport {
  const casesById = new Map<string, CaseResult[]>();

  for (const result of cases) {
    for (const id of result.checks) casesById.set(id, [...(casesById.get(id) ?? []), result]);
  }

  for (const id of wholeSuiteIds) casesById.set(id, [...cases]);

  const checks = Object.fromEntries(
    [...casesById].map(([id, results]) => [
      id,
      { outcome: checkOutcomeOf(results), cases: results.map((result) => result.id) },
    ]),
  );

  return { format: SUITE_REPORT_FORMAT, ...run, cases, checks };
}

function checkOutcomeOf(results: readonly CaseResult[]): CaseOutcome {
  if (results.some((result) => result.outcome === "failed")) return "failed";

  return results.every((result) => result.outcome === "passed") ? "passed" : "refused";
}
