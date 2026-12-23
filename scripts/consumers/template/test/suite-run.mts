// What the server suite's test files share: the consumer's target and expectations, and one run of
// `seampact test server` per kind of line, against the server the overlay starts or the apps the command starts.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { startServer } from "./server.mjs";
import { describeServerSuite, type ServerSuite } from "./server-suite.mjs";
import { SUITE_REFUSALS } from "./suite-refusals.mjs";
import { TARGET_INPUT_RULE_POINTERS } from "./target-input-rule-pointers.mjs";

export const CONSUMER_ROOT = join(import.meta.dirname, "..");

/** The server target the consumer was assembled for, which the harness writes beside its commit. */
export const SUITE_TARGET = readFileSync(join(CONSUMER_ROOT, ".seampact-target"), "utf8").trim();

/** The file a pack consumer's harness writes, naming the pack its contract applies (`@seampact/pack-hal`). */
const PACK_FILE = ".seampact-pack";
const PACK_PACKAGE_PREFIX = "@seampact/pack-";

// The apis every server consumer serves, the first one applying the pack.
const PACK_SERVED_APIS = ["tasks", "tasksService"];

/** Runs the HTTP profiles of the suite against the server the overlay starts and its variant apps. */
export async function describeHttpProfiles(profiles: readonly string[]): Promise<void> {
  await describeOnServer((baseUrl) => ({ ...consumerSuite(profiles), server: { baseUrl } }));
}

/** Runs the boot profile, each case in an app of its own started with a misconfigured variant. */
export async function describeBootProfile(): Promise<void> {
  await describeServerSuite({
    ...consumerSuite(["boot"]),
    appCommand: appCommand("boot-entry.mts"),
  });
}

/** Runs the profile of the pack the consumer's contract applies against the server the overlay starts. */
export async function describePackProfile(): Promise<void> {
  const packageName = readFileSync(join(CONSUMER_ROOT, PACK_FILE), "utf8").trim();
  const profile = `pack:${packageName.replace(PACK_PACKAGE_PREFIX, "")}`;

  await describeOnServer((baseUrl) => ({
    ...consumerSuite([profile]),
    server: { baseUrl, apis: PACK_SERVED_APIS },
    contractDirectory: "contract",
  }));
}

async function describeOnServer(suiteOn: (baseUrl: string) => ServerSuite): Promise<void> {
  const server = await startServer();

  try {
    await describeServerSuite({
      ...suiteOn(server.baseUrl),
      appCommand: appCommand("serve-entry.mts"),
    });
  } finally {
    await server.close();
  }
}

function consumerSuite(profiles: readonly string[]): ServerSuite {
  return {
    target: SUITE_TARGET,
    profiles,
    expectations: { refusals: SUITE_REFUSALS, inputRulePointers: TARGET_INPUT_RULE_POINTERS },
    directory: CONSUMER_ROOT,
    reportDirectory: join(CONSUMER_ROOT, "reports"),
  };
}

function appCommand(entry: string): readonly string[] {
  return [process.execPath, "--import", "tsx", join("test", entry)];
}
