import { existsSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, test } from "vitest";
import {
  JVM_TARGETS,
  PHP_TARGETS,
  PYTHON_TARGETS,
} from "../../packages/core/spec/src/compatibility/index.ts";
import { referenceApis } from "./family-cases.ts";
import { FIXTURES_ROOT } from "./fixtures.ts";
import { allNativeCases, configText, entryOf, NATIVE_EXPECTED_ROOT } from "./native-cases.ts";
import { NATIVE_CASE_PREFIX, NATIVE_TARGETS } from "./native-targets.ts";

const COMPATIBILITY_PACKAGES: readonly string[] = [
  ...PHP_TARGETS.map((target) => target.package),
  ...PYTHON_TARGETS.map((target) => target.package),
  ...JVM_TARGETS.map((target) => target.package),
];

describe("the native cases", () => {
  test("every target names the 1.x package of the compatibility matrix", () => {
    for (const target of NATIVE_TARGETS) expect(COMPATIBILITY_PACKAGES).toContain(target.use);

    expect(NATIVE_TARGETS.map((target) => target.id)).toHaveLength(COMPATIBILITY_PACKAGES.length);
  });

  test("a target has one case per accepted api of the reference and one per enumerated option value", () => {
    const apis = referenceApis();

    for (const target of NATIVE_TARGETS) {
      const accepted = apis.filter((api) => !(api.directory in target.refusedApis));
      const cases = allNativeCases().filter((nativeCase) => nativeCase.target.id === target.id);

      expect(cases).toHaveLength(accepted.length + target.optionCases.length);
    }
  });

  test("a refused api has no case, and each refusal says why", () => {
    for (const target of NATIVE_TARGETS)
      for (const [directory, refusal] of Object.entries(target.refusedApis)) {
        expect(refusal).not.toBe("");
        expect(
          allNativeCases().some(
            (nativeCase) =>
              nativeCase.target.id === target.id && nativeCase.name.endsWith(`-${directory}`),
          ),
        ).toBe(false);
      }
  });

  test("the case names are unique, prefixed with the target id, and name the recorded tree", () => {
    const names = allNativeCases().map((nativeCase) => nativeCase.name);

    expect(new Set(names).size).toBe(names.length);

    for (const nativeCase of allNativeCases()) {
      expect(nativeCase.name).toBe(
        `${NATIVE_CASE_PREFIX}${nativeCase.target.id}-${nativeCase.variant}`,
      );
    }
  });

  test("a case's config holds one entry of the 1.x package on the case's api, with its options", () => {
    const nativeCase = allNativeCases().find((each) => each.name === "native-laravel-routes-file");

    expect(nativeCase).toBeDefined();

    if (nativeCase === undefined) return;

    expect(entryOf(nativeCase)).toEqual({
      id: "api",
      out: "Api",
      use: "seampact/laravel",
      api: "tasks",
      options: { routes: "file" },
    });
    expect(configText(nativeCase)).toContain("outDir: app/Generated\n");
    expect(configText(nativeCase)).toContain("openapi: none\n");
  });

  test("the spring-boot entry names its package and leaves its directory to the entry id", () => {
    const nativeCase = allNativeCases().find((each) => each.name === "native-spring-boot-tasks");

    if (nativeCase === undefined) throw new Error("the spring-boot tasks case exists");

    expect(entryOf(nativeCase)).toEqual({
      id: "api",
      use: "io.github.jubasse:seampact-spring-boot",
      api: "tasks",
      options: { package: "com.example.api" },
    });
  });

  test("every written case has its recorded tree once the recorder ran", () => {
    for (const nativeCase of allNativeCases()) {
      const tree = join(NATIVE_EXPECTED_ROOT, nativeCase.target.id, nativeCase.variant);

      expect(existsSync(join(FIXTURES_ROOT, "cli", nativeCase.name, "cli.json"))).toBe(true);
      expect(existsSync(tree), `${nativeCase.name} has no recorded tree`).toBe(true);
    }
  });
});
