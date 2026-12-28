import { expect, test } from "vitest";
import { expectedFilesOf, loadOracleContext } from "./expected.ts";
import { discoverFixtures, readExcluded } from "./fixtures.ts";
import { discoverTargets } from "./targets.ts";

test("a half that reports gets a diagnostics file and an api with schema calls gets a call log", async () => {
  const context = await loadOracleContext();
  const excluded = readExcluded();
  const filesOf = async (path: string) => {
    const target = discoverTargets().find((candidate) => candidate.path === path);

    if (target === undefined) throw new Error(`no fixture ${path}`);

    return expectedFilesOf(context, target, excluded);
  };

  const names = [...(await filesOf("bundle-channels/imports/tasks-service")).keys()];

  expect(names).toContain("halves/tasksService/02-tree.nodes.diagnostics.json");
  expect([...(await filesOf("big-integers/above-2-pow-53")).keys()]).toContain(
    "schema-calls/bigints.json",
  );
  expect(names.filter((name) => name.endsWith(".diagnostics.json")).length).toBeLessThan(
    names.filter((name) => name.startsWith("halves/")).length,
  );
});

test("a converted fixture is one workspace: no fixture is found below it", () => {
  const converted = discoverFixtures().filter(({ path }) => path.startsWith("converted/"));

  expect(converted.length).toBeGreaterThan(0);

  for (const { path } of converted)
    expect(converted.filter((other) => other.path.startsWith(`${path}/`))).toEqual([]);
});
