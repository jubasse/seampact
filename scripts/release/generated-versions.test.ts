import { execFileSync } from "node:child_process";
import { lstatSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { GENERATED_HEADER, GOLDEN_TREES, generatedVersionEdits } from "./generated-versions.ts";
import { isJsonRecord } from "./json-record.ts";
import { ReleaseError } from "./release-version.ts";

const REPOSITORY_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

// The reference outputs the oracle compares against. They keep the version they were recorded at, which the oracle
// maps to the version of the binary, so the stamp never rewrites them.
const RECORDED_OUTPUTS_DIRECTORY = "fixtures/expected";
// A published package: every one is at the version of the repository.
const VERSION_MANIFEST = "packages/core/spec/package.json";

// The version the committed goldens carry: the last release on develop, the release itself once stamped. Test
// vectors at other versions are not the stamp's business.
const STAMPED_VERSION = repositoryVersion();

function repositoryVersion(): string {
  const manifest: unknown = JSON.parse(
    readFileSync(join(REPOSITORY_ROOT, VERSION_MANIFEST), "utf8"),
  );

  if (!isJsonRecord(manifest) || typeof manifest.version !== "string")
    throw new Error(`${VERSION_MANIFEST} has no version: restore its \`version\` field`);

  return manifest.version;
}

// A tracked link is left out: what it points to is tracked at its own path.
function trackedFiles(): string[] {
  return execFileSync("git", ["ls-files", "-z"], {
    cwd: REPOSITORY_ROOT,
    encoding: "utf8",
    maxBuffer: 1 << 28,
  })
    .split("\0")
    .filter((file) => file !== "" && !lstatSync(join(REPOSITORY_ROOT, file)).isSymbolicLink());
}

function isUnderGoldenTree(file: string): boolean {
  return GOLDEN_TREES.some((tree) => file.startsWith(`${tree.directory}/`));
}

function isRecordedOutput(file: string): boolean {
  return file.startsWith(`${RECORDED_OUTPUTS_DIRECTORY}/`);
}

function carriesGeneratorVersion(file: string): boolean {
  const content = readFileSync(join(REPOSITORY_ROOT, file), "utf8");

  return GOLDEN_TREES.some(
    (tree) =>
      file.endsWith(tree.form.extension) &&
      [tree.form, GENERATED_HEADER].some((form) =>
        [...content.matchAll(form.line)].some((match) => match[2] === STAMPED_VERSION),
      ),
  );
}

describe("generated versions", () => {
  it("finds every tracked file that embeds a generator version inside a golden tree", () => {
    const outside = trackedFiles()
      .filter((file) => !isUnderGoldenTree(file) && !isRecordedOutput(file))
      .filter(carriesGeneratorVersion);

    expect(outside, "add the tree to GOLDEN_TREES").toEqual([]);
  });

  it("refuses a missing golden directory by name", () => {
    const root = mkdtempSync(join(tmpdir(), "seampact-stamp-"));

    try {
      expect(() => generatedVersionEdits(root, "1.0.0")).toThrow(ReleaseError);
      expect(() => generatedVersionEdits(root, "1.0.0")).toThrow(
        /python\/drf\/drf_tests\/generated does not exist/,
      );
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
});
