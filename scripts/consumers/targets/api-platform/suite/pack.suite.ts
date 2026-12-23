// Runs `seampact test server` with the `pack:api-platform` profile against the API Platform consumer built over the
// reference contract with `@seampact/pack-api-platform` applied (ADR 0015 "Suite profiles"), served by PHP's built-in
// server: the default cases read through the pack's JSON-LD format and Hydra paging, then the pack's own cases. The
// app directory and the report directory come from the environment: SEAMPACT_API_PLATFORM_PACK_APP and
// SEAMPACT_API_PLATFORM_REPORTS.
import { resolve } from "node:path";
import { goldenPackSuite } from "../../../golden-pack-profile.ts";
import { describeSuiteOnApp } from "../../../served-app-suite.ts";
import { requiredEnvironment, startApiPlatformApp } from "./api-platform-app.ts";
import { API_PLATFORM_SUITE_REFUSALS } from "./suite-refusals.ts";

const app = resolve(requiredEnvironment("SEAMPACT_API_PLATFORM_PACK_APP"));
const reportDirectory = resolve(requiredEnvironment("SEAMPACT_API_PLATFORM_REPORTS"));

await describeSuiteOnApp(
  () => startApiPlatformApp(app),
  (baseUrl) => ({
    target: "api-platform",
    expectations: { refusals: API_PLATFORM_SUITE_REFUSALS },
    directory: app,
    reportDirectory,
    ...goldenPackSuite("api-platform", baseUrl),
  }),
);
