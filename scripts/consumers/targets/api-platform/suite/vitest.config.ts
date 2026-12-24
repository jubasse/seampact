// Runs the http suite against the assembled API Platform consumer; never part of the repository's own test run.
import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: ["scripts/consumers/targets/api-platform/suite/*.suite.ts"],
    // The suite files serve one app and share its control file, so they run one after the other.
    fileParallelism: false,
    testTimeout: 30_000,
  },
});
