import { spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";

// Generates three Laravel native cases (a paged api, an all-cookieless api, the route-table file) with the Rust
// binary and runs `pint --test` with the default `laravel` preset on what it wrote. Run from the repository root:
//   node --experimental-strip-types scripts/laravel-pint/check.ts --seampact target/debug/seampact --pint <vendor/bin/pint>
// Exits 1 when Pint reports a violation or a generation fails.

const CASES = [
  "native-laravel-tasks",
  "native-laravel-tasks-service",
  "native-laravel-routes-file",
];
const CASES_ROOT = "fixtures/cli";
const CONFIG_FILE = "seampact.config.yaml";
const OUT_DIRECTORY = "app/Generated";
const RENAMED_TARGET = "seampact/laravel";
const TARGET = "laravel";

function run(
  program: string,
  args: readonly string[],
  cwd: string,
): { ok: boolean; output: string } {
  const result = spawnSync(program, args, { cwd, encoding: "utf8" });

  return { ok: result.status === 0, output: `${result.stdout}${result.stderr}` };
}

function checkCase(name: string, seampact: string, pint: string): boolean {
  const root = mkdtempSync(join(tmpdir(), `${name}-`));

  try {
    cpSync(join(CASES_ROOT, name, "tree"), root, { recursive: true });

    const config = readFileSync(join(root, CONFIG_FILE), "utf8");

    writeFileSync(join(root, CONFIG_FILE), config.replaceAll(RENAMED_TARGET, TARGET));

    const generated = run(seampact, ["generate"], root);

    if (!generated.ok) {
      console.error(`${name}: generate failed\n${generated.output}`);

      return false;
    }

    const linted = run(pint, ["--test", "--preset", TARGET, "-v", join(root, OUT_DIRECTORY)], root);

    console.log(`${name}: ${linted.ok ? "pint clean" : "pint reports violations"}`);

    if (!linted.ok) console.error(linted.output);

    return linted.ok;
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

const { values } = parseArgs({
  options: { seampact: { type: "string" }, pint: { type: "string" } },
});

if (values.seampact === undefined || values.pint === undefined)
  throw new Error("pass --seampact <binary> and --pint <vendor/bin/pint>");

const seampact = resolve(values.seampact);
const pint = resolve(values.pint);
const results = CASES.map((name) => checkCase(name, seampact, pint));

process.exit(results.every(Boolean) ? 0 : 1);
