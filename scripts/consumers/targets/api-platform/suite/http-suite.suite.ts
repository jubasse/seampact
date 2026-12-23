// Runs `seampact test server` (the binary `SEAMPACT_BIN` names) with the `default`, `hand-written` and `boot` profiles
// against the assembled API Platform consumer (ADR 0015 "Suite profiles") served by PHP's built-in server, one report
// per profile. The app directories and the report directory come from the environment: SEAMPACT_API_PLATFORM_APP,
// SEAMPACT_API_PLATFORM_ALLOW_LISTED_APP, SEAMPACT_API_PLATFORM_ROUTE_CHECK_OFF_APP,
// SEAMPACT_API_PLATFORM_HOOK_CHECK_OFF_APP and SEAMPACT_API_PLATFORM_REPORTS.
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { bootAppCommand, type ConsumerBootApp } from "../../../boot-apps.ts";
import { describeSuiteOnApp } from "../../../served-app-suite.ts";
import { describeServerSuite } from "../../../template/test/server-suite.mts";
import { requiredEnvironment, startApiPlatformApp } from "./api-platform-app.ts";
import { API_PLATFORM_SUITE_REFUSALS } from "./suite-refusals.ts";

// Absolute, since the command and its apps run in the app directories.
const requiredPath = (name: string) => resolve(requiredEnvironment(name));

const app = requiredPath("SEAMPACT_API_PLATFORM_APP");
const bootAppDirectoryOf: Readonly<Record<ConsumerBootApp, string>> = {
  main: app,
  "allow-listed": requiredPath("SEAMPACT_API_PLATFORM_ALLOW_LISTED_APP"),
  "route-check-off": requiredPath("SEAMPACT_API_PLATFORM_ROUTE_CHECK_OFF_APP"),
  "hook-check-off": requiredPath("SEAMPACT_API_PLATFORM_HOOK_CHECK_OFF_APP"),
};
const consumerSuite = {
  target: "api-platform",
  expectations: { refusals: API_PLATFORM_SUITE_REFUSALS },
  directory: app,
  reportDirectory: requiredPath("SEAMPACT_API_PLATFORM_REPORTS"),
};

await describeSuiteOnApp(
  () => startApiPlatformApp(app),
  (baseUrl) => ({ ...consumerSuite, profiles: ["default", "hand-written"], server: { baseUrl } }),
);

// A boot is `cache:warmup` into a cache directory of its own, which builds the container (the boot check's compiler
// pass) and loads the routes (its route check), as a deploy's warm-up does.
const bootCacheRoot = mkdtempSync(join(tmpdir(), "seampact-api-platform-boot-"));

await describeServerSuite({
  ...consumerSuite,
  profiles: ["boot"],
  appCommand: bootAppCommand(
    bootAppDirectoryOf,
    'cd "$app" && SEAMPACT_SUITE_CACHE_DIR="$1/$$" php bin/console cache:warmup && echo "seampact-suite: started"',
    bootCacheRoot,
  ),
});
