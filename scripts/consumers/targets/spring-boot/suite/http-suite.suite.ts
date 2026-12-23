// Runs `seampact test server` (the binary `SEAMPACT_BIN` names) with the `default`, `hand-written`, `boot`,
// `pack:spring` and `pack:laravel` profiles against the Spring Boot consumer's jars (ADR 0015 "Suite profiles"), one
// report per profile. The jars and the report directory come from the environment: SEAMPACT_SPRING_JAR,
// SEAMPACT_SPRING_ALLOW_LISTED_JAR, SEAMPACT_SPRING_ROUTE_CHECK_OFF_JAR, SEAMPACT_SPRING_HOOK_CHECK_OFF_JAR,
// SEAMPACT_SPRING_PACK_JAR, SEAMPACT_SPRING_PACK_LARAVEL_JAR and SEAMPACT_SPRING_REPORTS.
import { mkdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { afterAll, beforeAll, describe, expect, test } from "vitest";
import { bootAppCommand, type ConsumerBootApp } from "../../../boot-apps.ts";
import { goldenPackSuite } from "../../../golden-pack-profile.ts";
import { describeSuiteOnApp } from "../../../served-app-suite.ts";
import { describeServerSuite } from "../../../template/test/server-suite.mts";
import { type RunningApp, startSpringApp } from "./spring-app.ts";

const SUITE_TIMEOUT_MS = 600_000;
const LIST_TASKS_PATH = "/v1/channels/10000000-0000-4000-8000-000000000001/tasks";

const jar = requiredPath("SEAMPACT_SPRING_JAR");
const bootJarOf: Readonly<Record<ConsumerBootApp, string>> = {
  main: jar,
  "allow-listed": requiredPath("SEAMPACT_SPRING_ALLOW_LISTED_JAR"),
  "route-check-off": requiredPath("SEAMPACT_SPRING_ROUTE_CHECK_OFF_JAR"),
  "hook-check-off": requiredPath("SEAMPACT_SPRING_HOOK_CHECK_OFF_JAR"),
};
const packJar = requiredPath("SEAMPACT_SPRING_PACK_JAR");
const packLaravelJar = requiredPath("SEAMPACT_SPRING_PACK_LARAVEL_JAR");
const reportDirectory = requiredPath("SEAMPACT_SPRING_REPORTS");
const { userToken } = readCredentials();
const consumerSuite = {
  target: "spring-boot",
  expectations: { refusals: {} },
  directory: reportDirectory,
  reportDirectory,
};

// The command and the apps it boots run in the report directory, so it exists before any of them.
mkdirSync(reportDirectory, { recursive: true });

// Absolute, since the command and its apps run in the report directory.
function requiredPath(name: string): string {
  const value = process.env[name];

  if (value === undefined || value === "") {
    throw new Error(
      `Set ${name}: the http suite runs against the consumer's built jars (see the README).`,
    );
  }

  return resolve(value);
}

// The user token of the credentials file the consumer's app reads.
function readCredentials(): { readonly userToken: string } {
  return JSON.parse(readFileSync(join(import.meta.dirname, "..", "credentials.json"), "utf8"));
}

// `pack:spring` proves Spring Data's page on the wire; `pack:laravel` a format that wraps every success body. Each
// pack jar serves the reference contract with the pack applied.
for (const [pack, packJarPath] of [
  ["spring", packJar],
  ["laravel", packLaravelJar],
] as const) {
  await describeSuiteOnApp(
    () => startSpringApp(packJarPath),
    (baseUrl) => ({ ...consumerSuite, ...goldenPackSuite(pack, baseUrl) }),
  );
}

// A null page is the handler's failure, not a reply to send as written: the api's 500 under `responses: warn` too,
// as on Node.
describe("under responses: warn, a handler's null page", () => {
  let app: RunningApp | undefined;

  beforeAll(async () => {
    app = await startSpringApp(jar, { "seampact.tasks.responses": "warn" });
  }, SUITE_TIMEOUT_MS);

  afterAll(async () => {
    await app?.close();
  });

  test("a handler's null page is the api's 500", async () => {
    const loaded = await fetch(`${app?.baseUrl}/__seampact/script`, {
      method: "PUT",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ answers: { "tasks.listTasks": { status: 200, body: null } } }),
    });

    expect(loaded.status).toBe(204);

    const response = await fetch(`${app?.baseUrl}${LIST_TASKS_PATH}`, {
      headers: { authorization: `Bearer ${userToken}` },
    });

    expect(response.status).toBe(500);
  });
});

// Behind a prefix-stripping proxy the app sets the forwarded-headers strategy; the boundary strips the request's own
// context path, so a contract route still matches (ADR 0022 "Routes").
describe("behind a proxy with a forwarded prefix", () => {
  let app: RunningApp | undefined;

  beforeAll(async () => {
    app = await startSpringApp(jar, { "server.forward-headers-strategy": "framework" });
  }, SUITE_TIMEOUT_MS);

  afterAll(async () => {
    await app?.close();
  });

  test("a contract route answers under the forwarded prefix", async () => {
    const response = await fetch(`${app?.baseUrl}/v1/health`, {
      headers: { "x-forwarded-prefix": "/edge" },
    });

    expect(response.status).toBe(200);
  });
});

await describeSuiteOnApp(
  () => startSpringApp(jar),
  (baseUrl) => ({ ...consumerSuite, profiles: ["default", "hand-written"], server: { baseUrl } }),
);

// A variant built from another app config boots that config's jar (`boot-apps.ts`); the other cases boot the first.
await describeServerSuite({
  ...consumerSuite,
  profiles: ["boot"],
  appCommand: bootAppCommand(bootJarOf, 'exec java -jar "$app"'),
});
