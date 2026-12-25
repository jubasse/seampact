import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, beforeAll, describe, expect, test } from "vitest";

// The module is compiled into the binary, so the test runs the copy a generate run wrote, as the oracle records it.
const RECORDED_GENERATE_RUN = join(
  dirname(fileURLToPath(import.meta.url)),
  "../../../../fixtures/expected/cli/family-zod-rules-seampact-consistent/cli/01-transcript.json",
);
const WIRE_CHECKS_FILE = "src/__generated__/validators/tasks/wire-checks.ts";

function recordedWireChecks(): string {
  const transcript: { written?: Record<string, { text?: string }> } = JSON.parse(
    readFileSync(RECORDED_GENERATE_RUN, "utf8"),
  );
  const text = transcript.written?.[WIRE_CHECKS_FILE]?.text;

  if (text === undefined) {
    throw new Error(`${RECORDED_GENERATE_RUN} holds no written file ${WIRE_CHECKS_FILE}`);
  }

  return text;
}

const temporaryRoot = mkdtempSync(join(tmpdir(), "seampact-wire-checks-"));

let isIntegerMultiple: (value: number, integerStep: string) => boolean;

beforeAll(async () => {
  const modulePath = join(temporaryRoot, "wire-checks.ts");

  writeFileSync(modulePath, recordedWireChecks());
  ({ isIntegerMultiple } = await import(modulePath));
});

afterAll(() => rmSync(temporaryRoot, { recursive: true, force: true }));

describe("the exact integer multiple check of the generated wire checks", () => {
  test.each([
    [9114, "7", true],
    [9113, "7", false],
    [9007199254740988, "7", true],
    [9007199254740987, "7", false],
    [-9, "3", true],
    [0, "5", true],
  ])("%s is a multiple of the integer step %s: %s", (value, integerStep, expected) => {
    expect(isIntegerMultiple(value, integerStep)).toBe(expected);
  });

  test("a value that is no integer is left to the integer check", () => {
    expect(isIntegerMultiple(1.5, "7")).toBe(true);
  });
});
