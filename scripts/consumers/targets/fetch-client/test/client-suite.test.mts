// `seampact test client` over the generated fetch client: the fake server of the binary checks what
// each call sends and receives, through `client-driver.mts`.
import { execFile } from "node:child_process";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { expect, test } from "vitest";

const BINARY_VARIABLE = "SEAMPACT_BIN";
const CONSUMER_ROOT = fileURLToPath(new URL("..", import.meta.url));
const REPORT_FILE = "reports/client-suite.json";
const APIS = "tasks,tasksService,tasksResponses,tasksPaging";
// The cases of the operations this consumer's config leaves out of the client.
const EXPECTED_REFUSALS = ["if-match-passed", "two-success-statuses"];
const SUITE_TIMEOUT_MS = 60_000;

const run = promisify(execFile);

interface ReportedCase {
  readonly id: string;
  readonly outcome: string;
}

function reportedCases(report: unknown): ReportedCase[] {
  if (
    typeof report !== "object" ||
    report === null ||
    !("cases" in report) ||
    !Array.isArray(report.cases)
  ) {
    throw new Error(`client suite: ${REPORT_FILE} holds no list of cases.`);
  }

  return report.cases;
}

test(
  "the generated fetch client passes the client cases",
  async () => {
    const binary = process.env[BINARY_VARIABLE];

    if (binary === undefined) {
      throw new Error(
        `client suite: set ${BINARY_VARIABLE} to the seampact binary that has 'test client' (cargo build -p seampact-cli, then ${BINARY_VARIABLE}=<repository>/target/debug/seampact).`,
      );
    }

    const target = (await readFile(`${CONSUMER_ROOT}.seampact-target`, "utf8")).trim();
    const driver = [process.execPath, "--import", "tsx", "test/client-driver.mts"];

    // A failed case ends the command with a failure, whose message holds what it printed.
    await run(
      binary,
      [
        "test",
        "client",
        "--target",
        target,
        "--apis",
        APIS,
        "--report",
        REPORT_FILE,
        "--",
        ...driver,
      ],
      { cwd: CONSUMER_ROOT },
    );

    const report: unknown = JSON.parse(await readFile(`${CONSUMER_ROOT}${REPORT_FILE}`, "utf8"));
    const refused = reportedCases(report)
      .filter((each) => each.outcome === "refused")
      .map((each) => each.id);

    expect(refused.sort()).toEqual(EXPECTED_REFUSALS);
  },
  SUITE_TIMEOUT_MS,
);
