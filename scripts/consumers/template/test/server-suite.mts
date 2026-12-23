// A consumer's run of `seampact test server`, turned into one test per case of each report: passed, or refused for
// a reason the consumer or the case itself names. The repository's own suites import it too.
import { execFile } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";
import { describe, expect, test } from "vitest";
import { seampactBinary } from "./seampact-binary.mjs";

/** A consumer's own facts, the file `--expectations` reads. */
export interface ConsumerExpectations {
  /** The cases the consumer's app does not run, by case id, with the reason the report names. */
  readonly refusals: Readonly<Record<string, string>>;
  /** Where the `input-rules` case's cross-member and unnamed rules point. */
  readonly inputRulePointers?: { readonly crossMember: string; readonly unnamed: string };
}

/** One command line: the HTTP profiles of a running server, the boot profile, or a pack profile. */
export interface ServerSuite {
  readonly target: string;
  readonly profiles: readonly string[];
  readonly expectations: ConsumerExpectations;
  /** The directory the command and the app it starts run in. */
  readonly directory: string;
  readonly reportDirectory: string;
  /** The running server, for every profile but `boot`; no `apis` means it serves every one. */
  readonly server?: { readonly baseUrl: string; readonly apis?: readonly string[] };
  /** The contract a pack profile reads. */
  readonly contractDirectory?: string;
  /** The command that starts the app as a variant: each boot case, or an HTTP case that needs one. */
  readonly appCommand?: readonly string[];
}

interface CaseResult {
  readonly id: string;
  readonly title: string;
  readonly outcome: "passed" | "failed" | "refused";
  readonly failures: readonly string[];
  readonly reason?: string;
}

interface Report {
  readonly profile: string;
  readonly cases: readonly CaseResult[];
}

// The boot profile starts one process per case, and the slowest framework takes a few seconds for each.
const COMMAND_TIMEOUT_MS = 300_000;
// A failing run prints every failure.
const COMMAND_OUTPUT_LIMIT = 16 * 1024 * 1024;

// The refusals the command makes by itself that no consumer has to name.
const OUTSIDE_TARGETS_REASON = /^the case applies only to /;
const PACK_REASONS: readonly RegExp[] = [
  /^the case reaches .+, which the pack's app does not serve$/,
  /^the case follows the reference's cursor paging style$/,
  /^the case writes the reference's signed `sort` parameter, /,
];

/** Runs the command and registers one test per case of the reports it wrote. */
export async function describeServerSuite(suite: ServerSuite): Promise<void> {
  for (const report of await reportsOf(suite)) {
    describe(`server suite, ${report.profile} profile`, () => {
      for (const result of report.cases) {
        test(`${result.id}: ${result.title}`, () => {
          expect(problemsOf(result, report.profile, suite.expectations)).toEqual([]);
        });
      }
    });
  }
}

async function reportsOf(suite: ServerSuite): Promise<Report[]> {
  const reportFiles = suite.profiles.map((profile) =>
    join(suite.reportDirectory, `http-suite-${profile.replace(":", "-")}.json`),
  );

  // A report of an earlier run must not stand for one this run did not write.
  await Promise.all(reportFiles.map((file) => rm(file, { force: true })));

  const commandFailure = await failureOfCommand(suite);

  const reports = await Promise.all(
    reportFiles.map((file) =>
      readReport(file).catch((error: unknown) => {
        throw commandFailure ?? error;
      }),
    ),
  );

  const failedCase = reports.some((report) =>
    report.cases.some((result) => result.outcome === "failed"),
  );

  // A command can fail with no failed case, such as a run that proves nothing.
  if (commandFailure !== undefined && !failedCase) throw commandFailure;

  return reports;
}

/** Runs the command; its failure is returned, since the reports say which case failed. */
async function failureOfCommand(suite: ServerSuite): Promise<Error | undefined> {
  const temporaryDirectory = await mkdtemp(join(tmpdir(), "seampact-expectations-"));
  const expectationsFile = join(temporaryDirectory, "expectations.json");

  try {
    await writeFile(expectationsFile, JSON.stringify(suite.expectations));

    // Asynchronous, since the server under test may run in this process.
    await promisify(execFile)(seampactBinary(), argumentsOf(suite, expectationsFile), {
      cwd: suite.directory,
      timeout: COMMAND_TIMEOUT_MS,
      maxBuffer: COMMAND_OUTPUT_LIMIT,
    });

    return undefined;
  } catch (error) {
    if (!(error instanceof Error)) throw error;

    return error;
  } finally {
    await rm(temporaryDirectory, { recursive: true, force: true });
  }
}

function argumentsOf(suite: ServerSuite, expectationsFile: string): string[] {
  const { server, contractDirectory, appCommand } = suite;

  return [
    "test",
    "server",
    "--target",
    suite.target,
    ...(server === undefined ? [] : ["--base-url", server.baseUrl]),
    ...(server?.apis === undefined ? [] : ["--apis", server.apis.join(",")]),
    ...suite.profiles.flatMap((profile) => ["--profile", profile]),
    ...(contractDirectory === undefined ? [] : ["--contract", contractDirectory]),
    "--report-dir",
    suite.reportDirectory,
    "--expectations",
    expectationsFile,
    ...(appCommand === undefined ? [] : ["--", ...appCommand]),
  ];
}

async function readReport(file: string): Promise<Report> {
  const report: unknown = JSON.parse(await readFile(file, "utf8"));

  if (!isReport(report)) throw new Error(`consumer suite: ${file} is not a server suite report.`);

  return report;
}

function isReport(report: unknown): report is Report {
  return (
    typeof report === "object" &&
    report !== null &&
    "profile" in report &&
    "cases" in report &&
    Array.isArray(report.cases)
  );
}

function problemsOf(
  result: CaseResult,
  profile: string,
  { refusals }: ConsumerExpectations,
): readonly string[] {
  if (result.outcome === "passed") return [];

  if (result.outcome === "failed") return result.failures;

  const reason = result.reason ?? "";
  const named = Object.hasOwn(refusals, result.id) && refusals[result.id] === reason;
  const madeByTheRun =
    OUTSIDE_TARGETS_REASON.test(reason) ||
    (profile.startsWith("pack:") && PACK_REASONS.some((pattern) => pattern.test(reason)));

  return named || madeByTheRun ? [] : [`refused without being named: ${reason}`];
}
