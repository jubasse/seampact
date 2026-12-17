// Runs the spatie adapter's conformance against the assembled Laravel spatie consumer; never part of the repository's own test run.
import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: ["scripts/consumers/targets/laravel-spatie/suite/*.suite.ts"],
    testTimeout: 30_000,
  },
});
