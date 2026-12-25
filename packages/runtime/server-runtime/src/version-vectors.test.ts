import { readFileSync } from "node:fs";
import { expect, test } from "vitest";
import { refuseCodeOfOtherVersion } from "./generator-version-check.js";

// The boot check gives the verdicts of the shared vectors, which the generate-time check of the Rust core
// (crates/family-node-server) gives too.

interface VersionVector {
  readonly installed: string;
  readonly generator: string;
  readonly serves: boolean;
}

// The shared vectors of `fixtures/vectors/`, which the Spring Boot, PHP and Python runtimes read too.
const VERSION_VECTORS: readonly VersionVector[] = JSON.parse(
  readFileSync(
    new URL("../../../../fixtures/vectors/runtime-versions.json", import.meta.url),
    "utf8",
  ),
).vectors;

function bootTimeServes(vector: VersionVector): boolean {
  try {
    refuseCodeOfOtherVersion({ id: "tasks", generatorVersion: vector.generator }, vector.installed);

    return true;
  } catch {
    return false;
  }
}

test.each(VERSION_VECTORS)("runtime $installed, generator $generator", (vector) => {
  expect(bootTimeServes(vector)).toBe(vector.serves);
});
