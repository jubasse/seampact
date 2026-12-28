// The fetch, axios and NestJS code of the scale contract, hundreds of named schemas over three apis, type-checks under
// the consumer's strict settings. `scale-contract` links the repository's fixture into the consumer.
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { expect, test } from "vitest";
import { seampactBinary } from "./seampact-binary.mjs";

const COMMAND_TIMEOUT_MS = 120_000;
const TEST_TIMEOUT_MS = 2 * COMMAND_TIMEOUT_MS;
const COMMAND_OUTPUT_LIMIT = 16 * 1024 * 1024;

const run = promisify(execFile);

async function outputOf(command: string, commandArguments: readonly string[]): Promise<string> {
  const options = { timeout: COMMAND_TIMEOUT_MS, maxBuffer: COMMAND_OUTPUT_LIMIT };

  try {
    return (await run(command, commandArguments, options)).stdout;
  } catch (error) {
    // tsc reports its errors on stdout, which the failure's own message leaves out.
    const { stdout, stderr } = error as { stdout: string; stderr: string };

    throw new Error(`${command} ${commandArguments.join(" ")} failed:\n${stdout}${stderr}`);
  }
}

test(
  "the fetch, axios and nestjs code of the scale contract type-checks under strict",
  async () => {
    await outputOf(seampactBinary(), ["generate", "--config", "seampact.scale.config.yaml"]);

    const typeErrors = await outputOf("pnpm", [
      "exec",
      "tsc",
      "--noEmit",
      "--project",
      "tsconfig.scale.json",
    ]);

    expect(typeErrors).toBe("");
  },
  TEST_TIMEOUT_MS,
);
