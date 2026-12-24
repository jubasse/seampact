import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { isAbsolute } from "node:path";

// The `seampact` binary a consumer generates and checks with; the consumer's suite reads the same variable.
const BINARY_VARIABLE = "SEAMPACT_BIN";

const HOW_TO_SET = `build it with \`cargo build -p seampact-cli\`, then set ${BINARY_VARIABLE}=<repository>/target/debug/seampact`;

export function requiredSeampactBinary(environment: NodeJS.ProcessEnv = process.env): string {
  const binary = environment[BINARY_VARIABLE];

  if (binary === undefined || binary === "") {
    throw new Error(`consumers: ${BINARY_VARIABLE} is not set: ${HOW_TO_SET}.`);
  }

  // The steps and the suite run from the consumer's directory, where a relative path names nothing.
  if (!isAbsolute(binary) || !existsSync(binary)) {
    throw new Error(
      `consumers: ${BINARY_VARIABLE}=${binary} is not the absolute path of a file: ${HOW_TO_SET}.`,
    );
  }

  return binary;
}

export function seampactVersion(binary: string): string {
  return execFileSync(binary, ["--version"], { encoding: "utf8" }).trim();
}
